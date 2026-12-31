//! A minimal client for the RRset endpoints of the [deSEC API](https://desec.readthedocs.io).

use std::time::Duration;

use reqwest::{Method, Response, StatusCode, Url, header};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The base URL of the deSEC DNS API.
pub const ENDPOINT: &str = "https://desec.io/api/v1";

/// The TTL of challenge records. deSEC rejects TTLs below the `minimum_ttl` of a zone, and 3600 is
/// safe for every zone.
const TXT_TTL: u32 = 3600;

/// How much of an answer is read.
const BODY_LIMIT: usize = 1 << 20;

const TIMEOUT: Duration = Duration::from_secs(30);

/// Why a call of the API failed.
#[derive(Debug, Error)]
pub enum DesecError {
    #[error("{0:?} is no URL of an API")]
    Endpoint(String),
    #[error("{method} request failed")]
    Request {
        method: Method,
        source: reqwest::Error,
    },
    #[error("decoding RRset")]
    Decode(#[from] serde_json::Error),
    /// The API refused. `detail` is its own message, after a colon, if it gave one.
    #[error("deSEC API {method} returned HTTP {status}{detail}")]
    Status {
        method: Method,
        status: u16,
        detail: String,
    },
}

/// The TXT RRset of one name in a zone.
#[derive(Debug, Clone, Copy)]
pub struct TxtName<'a> {
    pub zone: &'a str,
    /// The name relative to the zone, such as `_acme-challenge.www`.
    pub subname: &'a str,
}

#[derive(Serialize)]
struct NewRrset<'a> {
    subname: &'a str,
    #[serde(rename = "type")]
    kind: &'static str,
    ttl: u32,
    records: [&'a str; 1],
}

#[derive(Serialize)]
struct Records<'a> {
    records: &'a [String],
}

#[derive(Deserialize)]
struct Rrset {
    #[serde(default)]
    records: Vec<String>,
}

#[derive(Deserialize)]
struct Problem {
    detail: String,
}

/// An answer of the API, with the start of its body.
struct Answer {
    method: Method,
    status: StatusCode,
    body: Vec<u8>,
}

impl Answer {
    fn refused(self) -> DesecError {
        let detail = serde_json::from_slice::<Problem>(&self.body)
            .ok()
            .filter(|problem| !problem.detail.is_empty())
            .map(|problem| format!(": {}", problem.detail))
            .unwrap_or_default();
        DesecError::Status {
            method: self.method,
            status: self.status.as_u16(),
            detail,
        }
    }
}

/// The API as seen with one token.
pub struct Desec<'a> {
    http: &'a reqwest::Client,
    endpoint: &'a Url,
    token: &'a str,
}

/// The HTTP client of the API.
pub fn http_client() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder().timeout(TIMEOUT).build()
}

impl<'a> Desec<'a> {
    pub fn new(http: &'a reqwest::Client, endpoint: &'a Url, token: &'a str) -> Self {
        Self {
            http,
            endpoint,
            token,
        }
    }

    /// The values of the RRset, `None` if there is none.
    pub async fn records(&self, name: TxtName<'_>) -> Result<Option<Vec<String>>, DesecError> {
        let url = self.rrset_url(name)?;
        let answer = self.send(Method::GET, url, None::<&()>).await?;
        match answer.status {
            StatusCode::OK => Ok(Some(serde_json::from_slice::<Rrset>(&answer.body)?.records)),
            StatusCode::NOT_FOUND => Ok(None),
            _ => Err(answer.refused()),
        }
    }

    /// Creates the RRset with one value.
    pub async fn create(&self, name: TxtName<'_>, value: &str) -> Result<(), DesecError> {
        let url = self.url(&["domains", name.zone, "rrsets", ""])?;
        let rrset = NewRrset {
            subname: name.subname,
            kind: "TXT",
            ttl: TXT_TTL,
            records: [value],
        };
        let answer = self.send(Method::POST, url, Some(&rrset)).await?;
        match answer.status {
            StatusCode::CREATED | StatusCode::OK => Ok(()),
            _ => Err(answer.refused()),
        }
    }

    /// Replaces all values of an existing RRset.
    pub async fn replace(&self, name: TxtName<'_>, records: &[String]) -> Result<(), DesecError> {
        let url = self.rrset_url(name)?;
        let answer = self
            .send(Method::PATCH, url, Some(&Records { records }))
            .await?;
        match answer.status {
            StatusCode::OK => Ok(()),
            _ => Err(answer.refused()),
        }
    }

    /// Removes the RRset. One that is not there is not an error.
    pub async fn delete(&self, name: TxtName<'_>) -> Result<(), DesecError> {
        let url = self.rrset_url(name)?;
        let answer = self.send(Method::DELETE, url, None::<&()>).await?;
        match answer.status {
            StatusCode::NO_CONTENT | StatusCode::NOT_FOUND => Ok(()),
            _ => Err(answer.refused()),
        }
    }

    fn rrset_url(&self, name: TxtName<'_>) -> Result<Url, DesecError> {
        self.url(&["domains", name.zone, "rrsets", name.subname, "TXT", ""])
    }

    /// The endpoint followed by `segments`, each escaped. An empty last one ends it with `/`.
    fn url(&self, segments: &[&str]) -> Result<Url, DesecError> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut()
            .map_err(|()| DesecError::Endpoint(self.endpoint.to_string()))?
            .pop_if_empty()
            .extend(segments);
        Ok(url)
    }

    async fn send(
        &self,
        method: Method,
        url: Url,
        payload: Option<&impl Serialize>,
    ) -> Result<Answer, DesecError> {
        let failed = |source| DesecError::Request {
            method: method.clone(),
            source,
        };
        let mut request = self
            .http
            .request(method.clone(), url)
            .header(header::AUTHORIZATION, format!("Token {}", self.token))
            .header(header::ACCEPT, "application/json");
        if let Some(payload) = payload {
            request = request.json(payload);
        }
        let response = request.send().await.map_err(failed)?;
        let status = response.status();
        let body = read_body(response).await.map_err(failed)?;
        Ok(Answer {
            method,
            status,
            body,
        })
    }
}

/// The body, cut off at [`BODY_LIMIT`].
async fn read_body(mut response: Response) -> Result<Vec<u8>, reqwest::Error> {
    let mut body = Vec::new();
    while body.len() < BODY_LIMIT {
        let Some(chunk) = response.chunk().await? else {
            break;
        };
        body.extend_from_slice(&chunk);
    }
    body.truncate(BODY_LIMIT);
    Ok(body)
}

#[cfg(test)]
mod tests;
