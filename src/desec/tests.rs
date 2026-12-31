use rustls::crypto::aws_lc_rs;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};

use super::*;

const NAME: TxtName<'static> = TxtName {
    zone: "example.com",
    subname: "host",
};

/// A server that answers every request the same way.
async fn answering(status: u16, body: &str) -> (MockServer, Url) {
    let _ = aws_lc_rs::default_provider().install_default();
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(status).set_body_string(body))
        .mount(&server)
        .await;
    let endpoint = server.uri().parse().unwrap();
    (server, endpoint)
}

#[tokio::test]
async fn addresses_one_rrset_below_the_endpoint() {
    let (server, _) = answering(404, "").await;
    for endpoint in ["/api/v1", "/api/v1/"] {
        let endpoint = format!("{}{endpoint}", server.uri()).parse().unwrap();
        let http = http_client().unwrap();
        let api = Desec::new(&http, &endpoint, "token");

        api.records(NAME).await.unwrap();
    }

    for request in server.received_requests().await.unwrap() {
        assert_eq!(
            request.url.path(),
            "/api/v1/domains/example.com/rrsets/host/TXT/"
        );
    }
}

#[tokio::test]
async fn escapes_names_in_the_path() {
    let (_server, endpoint) = answering(404, "").await;
    let http = http_client().unwrap();
    let api = Desec::new(&http, &endpoint, "token");

    let url = api
        .rrset_url(TxtName {
            zone: "a/b",
            subname: "c?d",
        })
        .unwrap();

    assert_eq!(url.path(), "/domains/a%2Fb/rrsets/c%3Fd/TXT/");
}

#[tokio::test]
async fn reports_the_detail_of_the_api() {
    let (_server, endpoint) = answering(403, r#"{"detail":"No permission."}"#).await;
    let http = http_client().unwrap();

    let error = Desec::new(&http, &endpoint, "token")
        .records(NAME)
        .await
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "deSEC API GET returned HTTP 403: No permission."
    );
}

#[tokio::test]
async fn names_the_status_without_a_detail() {
    for body in [
        "",
        "<html>bad gateway</html>",
        r#"{"detail":""}"#,
        r#"{"detail":null}"#,
        r#"["unexpected","array"]"#,
    ] {
        let (_server, endpoint) = answering(502, body).await;
        let http = http_client().unwrap();

        let error = Desec::new(&http, &endpoint, "token")
            .records(NAME)
            .await
            .unwrap_err();

        assert_eq!(
            error.to_string(),
            "deSEC API GET returned HTTP 502",
            "{body}"
        );
    }
}

#[tokio::test]
async fn refuses_an_rrset_it_cannot_read() {
    for body in ["not json", "", r#"{"records":"not-a-list"}"#] {
        let (_server, endpoint) = answering(200, body).await;
        let http = http_client().unwrap();

        let answer = Desec::new(&http, &endpoint, "token").records(NAME).await;

        assert!(matches!(answer, Err(DesecError::Decode(_))), "{body}");
    }
}

#[tokio::test]
async fn takes_ok_for_a_created_rrset() {
    let (_server, endpoint) = answering(200, "{}").await;
    let http = http_client().unwrap();

    let created = Desec::new(&http, &endpoint, "token")
        .create(NAME, "v")
        .await;

    assert!(created.is_ok());
}

#[tokio::test]
async fn takes_a_missing_rrset_for_deleted() {
    let (_server, endpoint) = answering(404, "").await;
    let http = http_client().unwrap();

    let deleted = Desec::new(&http, &endpoint, "token").delete(NAME).await;

    assert!(deleted.is_ok());
}

#[tokio::test]
async fn names_the_method_of_a_request_that_fails() {
    let _ = aws_lc_rs::default_provider().install_default();
    // Nothing listens on port 1.
    let endpoint = "http://127.0.0.1:1".parse().unwrap();
    let http = http_client().unwrap();

    let error = Desec::new(&http, &endpoint, "token")
        .records(NAME)
        .await
        .unwrap_err();

    assert_eq!(error.to_string(), "GET request failed");
}
