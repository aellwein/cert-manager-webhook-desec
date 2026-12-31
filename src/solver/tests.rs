//! The solver as cert-manager drives it, against fakes of the Kubernetes and deSEC APIs.

mod fake;

use std::env;

use k8s_openapi::ByteString;
use kube::Config as KubeConfig;
use rustls::crypto::aws_lc_rs;
use serde_json::{Value, json};
use wiremock::{Mock, MockServer, ResponseTemplate, matchers};

use self::fake::FakeDesec;
use super::*;

const SECRET: &str = "desec-fake-secret";
const TOKEN: &str = "fake-desec-token-for-offline-tests";
const ZONE: &str = "example.com";
const NAME: &str = "_acme-challenge.example.com";
const SUBNAME: &str = "_acme-challenge";

/// A cluster that holds the secret `SECRET` in `namespace` with `data`.
async fn cluster(namespace: &str, data: &[(&str, &str)]) -> MockServer {
    let server = MockServer::start().await;
    let data: serde_json::Map<String, Value> = data
        .iter()
        .map(|(key, value)| {
            (
                (*key).to_owned(),
                json!(ByteString(value.as_bytes().to_vec())),
            )
        })
        .collect();
    let path = format!("/api/v1/namespaces/{namespace}/secrets/{SECRET}");
    Mock::given(matchers::path(path))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "apiVersion": "v1",
            "kind": "Secret",
            "metadata": { "name": SECRET, "namespace": namespace },
            "data": data,
        })))
        .mount(&server)
        .await;
    server
}

fn solver(cluster: &MockServer, endpoint: &str) -> DesecSolver {
    let _ = aws_lc_rs::default_provider().install_default();
    let config = KubeConfig::new(cluster.uri().parse().unwrap());
    let mut solver = DesecSolver::new(Client::try_from(config).unwrap()).unwrap();
    solver.endpoint = endpoint.parse().unwrap();
    solver
}

/// A solver whose secret holds the right token, and a fake that owns `ZONE`.
async fn setup() -> (MockServer, FakeDesec, DesecSolver) {
    let cluster = cluster("default", &[("api-token", TOKEN)]).await;
    let desec = FakeDesec::start(TOKEN, &[ZONE]).await;
    let solver = solver(&cluster, &desec.endpoint());
    (cluster, desec, solver)
}

/// What cert-manager sends. `fqdn` and `zone` are given without the trailing dot.
fn request(fqdn: &str, zone: &str, key: &str, config: Value) -> Challenge {
    serde_json::from_value(json!({
        "uid": "u",
        "action": "Present",
        "type": "dns-01",
        "dnsName": zone,
        "key": key,
        "resourceNamespace": "default",
        "resolvedFQDN": format!("{fqdn}."),
        "resolvedZone": format!("{zone}."),
        "config": config,
    }))
    .unwrap()
}

fn challenge(key: &str) -> Challenge {
    request(NAME, ZONE, key, json!({ "secretRef": SECRET }))
}

#[tokio::test]
async fn creates_the_rrset() {
    let (_cluster, desec, solver) = setup().await;

    solver.present(&challenge("key-one")).await.unwrap();

    assert_eq!(desec.records(ZONE, SUBNAME).unwrap(), [r#""key-one""#]);
    assert_eq!(desec.ttl(ZONE, SUBNAME), Some(3600));
}

/// A wildcard and its base domain make two challenges of one name.
#[tokio::test]
async fn adds_a_second_value_and_keeps_the_first() {
    let (_cluster, desec, solver) = setup().await;

    solver.present(&challenge("key-one")).await.unwrap();
    solver.present(&challenge("key-two")).await.unwrap();

    assert_eq!(
        desec.records(ZONE, SUBNAME).unwrap(),
        [r#""key-one""#, r#""key-two""#]
    );
}

/// The first two create the RRset, the last two change it.
#[tokio::test]
async fn keeps_every_value_of_simultaneous_calls() {
    let (_cluster, desec, solver) = setup().await;
    let [one, two, three, four] = ["one", "two", "three", "four"].map(challenge);

    let (first, second) = tokio::join!(solver.present(&one), solver.present(&two));
    first.unwrap();
    second.unwrap();
    assert_eq!(desec.records(ZONE, SUBNAME).unwrap().len(), 2);

    let (first, second) = tokio::join!(solver.present(&three), solver.present(&four));
    first.unwrap();
    second.unwrap();
    assert_eq!(desec.records(ZONE, SUBNAME).unwrap().len(), 4);

    let (first, second) = tokio::join!(solver.clean_up(&one), solver.clean_up(&two));
    first.unwrap();
    second.unwrap();
    let mut left = desec.records(ZONE, SUBNAME).unwrap();
    left.sort();
    assert_eq!(left, [r#""four""#, r#""three""#]);

    let (first, second) = tokio::join!(solver.clean_up(&three), solver.clean_up(&four));
    first.unwrap();
    second.unwrap();
    assert_eq!(desec.records(ZONE, SUBNAME), None);
}

#[tokio::test]
async fn repeats_present_and_clean_up_without_effect() {
    let (_cluster, desec, solver) = setup().await;
    let challenge = challenge("key-one");

    solver.present(&challenge).await.unwrap();
    solver.present(&challenge).await.unwrap();
    assert_eq!(desec.records(ZONE, SUBNAME).unwrap().len(), 1);

    solver.clean_up(&challenge).await.unwrap();
    solver.clean_up(&challenge).await.unwrap();
    assert_eq!(desec.records(ZONE, SUBNAME), None);
}

#[tokio::test]
async fn uses_the_name_relative_to_the_zone() {
    let (_cluster, desec, solver) = setup().await;
    let name = format!("_acme-challenge.www.{ZONE}");
    let challenge = request(&name, ZONE, "k", json!({ "secretRef": SECRET }));

    solver.present(&challenge).await.unwrap();

    assert!(desec.records(ZONE, "_acme-challenge.www").is_some());
}

#[tokio::test]
async fn cleans_up_only_its_own_value() {
    let (_cluster, desec, solver) = setup().await;
    desec.seed(ZONE, SUBNAME, &[r#""other""#, r#""key-one""#]);

    solver.clean_up(&challenge("key-one")).await.unwrap();
    assert_eq!(desec.records(ZONE, SUBNAME).unwrap(), [r#""other""#]);

    // A value that is not there leaves the RRset alone.
    solver.clean_up(&challenge("key-one")).await.unwrap();
    assert_eq!(desec.records(ZONE, SUBNAME).unwrap(), [r#""other""#]);
}

#[tokio::test]
async fn fails_for_a_zone_that_is_not_owned() {
    let cluster = cluster("default", &[("api-token", TOKEN)]).await;
    let desec = FakeDesec::start(TOKEN, &[]).await;

    let done = solver(&cluster, &desec.endpoint())
        .present(&challenge("k"))
        .await;

    assert!(matches!(done, Err(SolveError::Api { .. })));
}

#[tokio::test]
async fn passes_on_why_the_api_refused() {
    let cluster = cluster("default", &[("api-token", "wrong-token")]).await;
    let desec = FakeDesec::start(TOKEN, &[ZONE]).await;

    let error = solver(&cluster, &desec.endpoint())
        .present(&challenge("k"))
        .await
        .unwrap_err();

    let SolveError::Api { what, source } = error else {
        panic!("{error:?}");
    };
    assert_eq!(what, "reading TXT RRset _acme-challenge in example.com");
    assert_eq!(
        source.to_string(),
        "deSEC API GET returned HTTP 401: Invalid token."
    );
}

/// Each step that can fail after the RRset was read.
#[tokio::test]
async fn fails_if_a_change_is_refused() {
    for (records, clean_up, step) in [
        (None, false, "creating"),
        (Some(r#""other""#), false, "adding value to"),
        (Some(r#""k""#), true, "deleting"),
        (Some(r#""k","other""#), true, "removing value from"),
    ] {
        let cluster = cluster("default", &[("api-token", TOKEN)]).await;
        let desec = MockServer::start().await;
        let read = match records {
            None => ResponseTemplate::new(404),
            Some(records) => ResponseTemplate::new(200).set_body_json(json!({
                "records": records.split(',').collect::<Vec<_>>(),
            })),
        };
        Mock::given(matchers::method("GET"))
            .respond_with(read)
            .mount(&desec)
            .await;
        Mock::given(matchers::any())
            .respond_with(ResponseTemplate::new(500))
            .with_priority(10)
            .mount(&desec)
            .await;
        let solver = solver(&cluster, &desec.uri());

        let done = if clean_up {
            solver.clean_up(&challenge("k")).await
        } else {
            solver.present(&challenge("k")).await
        };

        let error = done.unwrap_err().to_string();
        assert!(error.starts_with(step), "{error}");
    }
}

#[tokio::test]
async fn fails_without_the_secret() {
    let cluster = MockServer::start().await;
    let solver = solver(&cluster, desec::ENDPOINT);

    for done in [
        solver.present(&challenge("k")).await,
        solver.clean_up(&challenge("k")).await,
    ] {
        assert!(matches!(
            done,
            Err(SolveError::Secret(SecretError::Read { .. }))
        ));
    }
}

#[tokio::test]
async fn names_the_key_that_the_secret_lacks() {
    for data in [[("api-key", TOKEN)], [("api-token", "")]] {
        let cluster = cluster("default", &data).await;

        let error = solver(&cluster, desec::ENDPOINT)
            .present(&challenge("k"))
            .await
            .unwrap_err();

        assert!(
            error.to_string().contains(r#"has no "api-token""#),
            "{error}"
        );
    }
}

#[tokio::test]
async fn reads_the_configured_key_and_namespace() {
    let cluster = cluster("cert-manager", &[("token", TOKEN)]).await;
    let desec = FakeDesec::start(TOKEN, &[ZONE]).await;
    let config = json!({
        "secretRef": SECRET,
        "secretNamespace": "cert-manager",
        "secretKey": "token",
    });

    solver(&cluster, &desec.endpoint())
        .present(&request(NAME, ZONE, "k", config))
        .await
        .unwrap();

    assert!(desec.records(ZONE, SUBNAME).is_some());
}

/// An empty field and `null` count as not set, as in the releases written in Go.
#[tokio::test]
async fn takes_empty_and_null_fields_for_not_set() {
    let (_cluster, _desec, solver) = setup().await;
    for unset in [json!(""), Value::Null] {
        let config = json!({
            "secretRef": SECRET,
            "secretNamespace": unset,
            "secretKey": unset,
        });

        solver
            .present(&request(NAME, ZONE, "k", config))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn refuses_a_config_without_a_secret_or_of_the_wrong_shape() {
    let (cluster, _desec, solver) = setup().await;

    for config in [Value::Null, json!({}), json!({ "secretRef": "" })] {
        let done = solver.present(&request(NAME, ZONE, "k", config)).await;
        assert!(matches!(done, Err(SolveError::NoSecretRef)));
    }
    let done = solver
        .present(&request(NAME, ZONE, "k", json!({ "secretRef": 1 })))
        .await;
    assert!(matches!(done, Err(SolveError::Config(_))));

    // No secret is asked for without a name.
    assert!(cluster.received_requests().await.unwrap().is_empty());
}

#[test]
fn finds_the_name_of_a_challenge_in_its_zone() {
    let target_of = |fqdn: &str, zone: &str| {
        let mut challenge = challenge("k");
        challenge.resolved_fqdn = fqdn.to_owned();
        challenge.resolved_zone = zone.to_owned();
        target(&challenge)
            .map(|name| name.subname.to_owned())
            .map_err(|error| error.to_string())
    };

    let found = |subname: &str| Ok(subname.to_owned());
    assert_eq!(
        target_of("_acme-challenge.example.com.", "example.com."),
        found("_acme-challenge")
    );
    assert_eq!(
        target_of("_acme-challenge.www.example.com", "example.com"),
        found("_acme-challenge.www")
    );
    for (fqdn, zone) in [
        ("_acme-challenge.other.org.", "example.com."),
        ("notexample.com.", "example.com."),
        ("example.com.", "example.com."),
    ] {
        assert!(target_of(fqdn, zone).is_err(), "{fqdn}");
    }
}

#[tokio::test]
async fn is_named_desec() {
    let (_cluster, _desec, solver) = setup().await;

    assert_eq!(solver.name(), "desec");
}

/// The sequence of cert-manager against the live API. It only touches
/// `_acme-challenge.cert-manager-itest.<domain>`.
///
/// `DESEC_API_TOKEN=... DESEC_TEST_DOMAIN=example.com cargo test -- --ignored`
#[tokio::test]
#[ignore = "needs DESEC_API_TOKEN and DESEC_TEST_DOMAIN"]
async fn runs_a_challenge_against_desec() {
    let (Ok(token), Ok(domain)) = (env::var("DESEC_API_TOKEN"), env::var("DESEC_TEST_DOMAIN"))
    else {
        panic!("set DESEC_API_TOKEN and DESEC_TEST_DOMAIN");
    };
    let cluster = cluster("default", &[("api-token", &token)]).await;
    let solver = solver(&cluster, desec::ENDPOINT);
    let domain = domain.trim_end_matches('.');
    let challenge = request(
        &format!("_acme-challenge.cert-manager-itest.{domain}"),
        domain,
        "cert-manager-webhook-desec-integration-test",
        json!({ "secretRef": SECRET }),
    );

    // Clean up before judging, so that a failure leaves no record behind.
    let presented = solver.present(&challenge).await;
    let again = solver.present(&challenge).await;
    let cleaned = solver.clean_up(&challenge).await;
    let cleaned_again = solver.clean_up(&challenge).await;

    for done in [presented, again, cleaned, cleaned_again] {
        done.unwrap();
    }
}
