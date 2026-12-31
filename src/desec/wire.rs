//! Decodes what the API answers. It uses nothing else of the crate, so that the fuzz targets in
//! `fuzz/` can include this file.

use serde::Deserialize;

#[derive(Deserialize)]
struct Rrset {
    #[serde(default)]
    records: Vec<String>,
}

#[derive(Deserialize)]
struct Problem {
    detail: String,
}

/// The values of an RRset.
pub fn records(body: &[u8]) -> Result<Vec<String>, serde_json::Error> {
    serde_json::from_slice::<Rrset>(body).map(|rrset| rrset.records)
}

/// The message of the API after a colon, empty if it gave none.
pub fn detail(body: &[u8]) -> String {
    serde_json::from_slice::<Problem>(body)
        .ok()
        .filter(|problem| !problem.detail.is_empty())
        .map(|problem| format!(": {}", problem.detail))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_values_of_an_rrset() {
        let body =
            br#"{"subname":"_acme-challenge","type":"TXT","ttl":3600,"records":["\"token\""]}"#;

        assert_eq!(records(body).unwrap(), [r#""token""#]);
        assert!(records(br#"{"detail":"Not found."}"#).unwrap().is_empty());
    }

    #[test]
    fn refuses_what_is_no_rrset() {
        let bodies: [&[u8]; 4] = [
            br#"{"records":"not-a-list"}"#,
            b"null",
            b"<html>502 Bad Gateway</html>",
            b"",
        ];

        for body in bodies {
            assert!(records(body).is_err(), "{}", String::from_utf8_lossy(body));
        }
    }

    #[test]
    fn takes_the_message_of_a_refusal_if_there_is_one() {
        assert_eq!(
            detail(br#"{"detail":"Authentication failed."}"#),
            ": Authentication failed."
        );
        let bodies: [&[u8]; 5] = [
            br#"{"detail":""}"#,
            br#"{"detail":null}"#,
            br#"["unexpected","array"]"#,
            b"<html>503 Service Unavailable</html>",
            b"",
        ];

        for body in bodies {
            assert_eq!(detail(body), "", "{}", String::from_utf8_lossy(body));
        }
    }
}
