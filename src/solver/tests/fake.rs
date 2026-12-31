//! An in-memory stand-in for the RRset endpoints of the deSEC API, as far as the solver uses them.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use serde_json::{Value, json};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate, matchers::any};

/// How long a read takes to answer, so that calls which run at the same time all read before any of
/// them writes, unless the solver keeps them apart.
const READ_DELAY: Duration = Duration::from_millis(50);

/// RRsets by zone and subname.
type Rrsets = Arc<Mutex<HashMap<(String, String), Value>>>;

pub struct FakeDesec {
    server: MockServer,
    rrsets: Rrsets,
}

struct Api {
    token: String,
    zones: Vec<String>,
    rrsets: Rrsets,
}

fn refused(status: u16, detail: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({ "detail": detail }))
}

fn lock(rrsets: &Rrsets) -> MutexGuard<'_, HashMap<(String, String), Value>> {
    rrsets.lock().unwrap()
}

impl Respond for Api {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let authorization = request.headers.get("authorization");
        if authorization.and_then(|value| value.to_str().ok())
            != Some(&format!("Token {}", self.token))
        {
            return refused(401, "Invalid token.");
        }
        let path: Vec<&str> = request.url.path().trim_matches('/').split('/').collect();
        let ["api", "v1", "domains", zone, "rrsets", rest @ ..] = path.as_slice() else {
            return refused(404, "Not found.");
        };
        if !self.zones.iter().any(|owned| owned == zone) {
            return refused(404, "Not found.");
        }
        let body = || serde_json::from_slice::<Value>(&request.body);
        let mut rrsets = lock(&self.rrsets);
        match (request.method.as_str(), rest) {
            ("POST", []) => {
                let Ok(rrset) = body() else {
                    return refused(400, "invalid JSON body");
                };
                let Some(subname) = rrset["subname"].as_str() else {
                    return refused(400, "no subname");
                };
                let key = ((*zone).to_owned(), subname.to_owned());
                if rrsets.contains_key(&key) {
                    return refused(400, "RRset already exists.");
                }
                rrsets.insert(key, rrset.clone());
                ResponseTemplate::new(201).set_body_json(rrset)
            }
            (method, [subname, "TXT"]) => {
                let key = ((*zone).to_owned(), (*subname).to_owned());
                let Some(rrset) = rrsets.get_mut(&key) else {
                    return refused(404, "Not found.").set_delay(READ_DELAY);
                };
                match method {
                    "GET" => ResponseTemplate::new(200)
                        .set_body_json(rrset.clone())
                        .set_delay(READ_DELAY),
                    "PATCH" => {
                        let Ok(change) = body() else {
                            return refused(400, "invalid JSON body");
                        };
                        rrset["records"] = change["records"].clone();
                        ResponseTemplate::new(200).set_body_json(rrset.clone())
                    }
                    "DELETE" => {
                        rrsets.remove(&key);
                        ResponseTemplate::new(204)
                    }
                    _ => refused(405, "Method not allowed."),
                }
            }
            _ => refused(405, "Method not allowed."),
        }
    }
}

impl FakeDesec {
    /// Accepts `token` and owns `zones`.
    pub async fn start(token: &str, zones: &[&str]) -> Self {
        let server = MockServer::start().await;
        let rrsets = Rrsets::default();
        let api = Api {
            token: token.to_owned(),
            zones: zones.iter().map(ToString::to_string).collect(),
            rrsets: Arc::clone(&rrsets),
        };
        Mock::given(any()).respond_with(api).mount(&server).await;
        Self { server, rrsets }
    }

    pub fn endpoint(&self) -> String {
        format!("{}/api/v1", self.server.uri())
    }

    /// Stores an RRset as if it had been created earlier.
    pub fn seed(&self, zone: &str, subname: &str, records: &[&str]) {
        lock(&self.rrsets).insert(
            (zone.to_owned(), subname.to_owned()),
            json!({ "subname": subname, "type": "TXT", "ttl": 3600, "records": records }),
        );
    }

    fn rrset(&self, zone: &str, subname: &str) -> Option<Value> {
        lock(&self.rrsets)
            .get(&(zone.to_owned(), subname.to_owned()))
            .cloned()
    }

    pub fn records(&self, zone: &str, subname: &str) -> Option<Vec<String>> {
        let rrset = self.rrset(zone, subname)?;
        serde_json::from_value(rrset["records"].clone()).ok()
    }

    pub fn ttl(&self, zone: &str, subname: &str) -> Option<u64> {
        self.rrset(zone, subname)?["ttl"].as_u64()
    }
}
