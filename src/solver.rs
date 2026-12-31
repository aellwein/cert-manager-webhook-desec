//! The solver `desec`: keeps the value of each challenge in the TXT RRset of its name.

mod locks;

use cert_manager_webhook::{BoxError, Challenge, Secret, SecretError, Solver, read_secret};
use kube::Client;
use reqwest::Url;
use serde::Deserialize;
use thiserror::Error;
use tokio::sync::OwnedMutexGuard;
use tracing::info;

use self::locks::Locks;
use crate::desec::{self, Desec, DesecError, TxtName};

/// The key of the secret that holds the token, if the issuer does not name one.
const DEFAULT_SECRET_KEY: &str = "api-token";

/// The `config` of an issuer. A field that is empty counts as not set.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    secret_ref: Option<String>,
    secret_namespace: Option<String>,
    secret_key: Option<String>,
}

#[derive(Debug, Error)]
pub enum SolveError {
    #[error("error decoding solver config")]
    Config(#[from] serde_json::Error),
    #[error("the solver config has no secretRef")]
    NoSecretRef,
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error("{0} is the zone apex, not a challenge name")]
    Apex(String),
    #[error("{fqdn} is not inside zone {zone}")]
    Outside { fqdn: String, zone: String },
    /// `what` says which step on which RRset.
    #[error("{what}")]
    Api { what: String, source: DesecError },
}

/// A name without the dot that may end it.
fn undotted(name: &str) -> &str {
    name.strip_suffix('.').unwrap_or(name)
}

/// Where the record of a challenge is.
fn target(challenge: &Challenge) -> Result<TxtName<'_>, SolveError> {
    let fqdn = undotted(&challenge.resolved_fqdn);
    let zone = undotted(&challenge.resolved_zone);
    if fqdn == zone {
        return Err(SolveError::Apex(fqdn.to_owned()));
    }
    fqdn.strip_suffix(zone)
        .and_then(|rest| rest.strip_suffix('.'))
        .map(|subname| TxtName { zone, subname })
        .ok_or_else(|| SolveError::Outside {
            fqdn: fqdn.to_owned(),
            zone: zone.to_owned(),
        })
}

/// Says which step failed.
fn during(step: &str, name: TxtName<'_>) -> impl FnOnce(DesecError) -> SolveError {
    let what = format!("{step} TXT RRset {} in {}", name.subname, name.zone);
    |source| SolveError::Api { what, source }
}

/// deSEC wants the value of a TXT record in quotes.
fn txt_value(key: &str) -> String {
    format!("\"{key}\"")
}

pub struct DesecSolver {
    kube: Client,
    http: reqwest::Client,
    endpoint: Url,
    /// A change reads the values of a record and writes them back, which must not overlap.
    locks: Locks,
}

impl DesecSolver {
    pub fn new(kube: Client) -> Result<Self, BoxError> {
        Ok(Self {
            kube,
            http: desec::http_client()?,
            endpoint: desec::ENDPOINT.parse()?,
            locks: Locks::default(),
        })
    }

    /// The token in the secret that the issuer refers to. It is read for every challenge, so that
    /// a new one takes effect at once.
    async fn token(&self, challenge: &Challenge) -> Result<Secret, SolveError> {
        let config: Config = challenge.config()?;
        let set = |field: Option<String>| field.filter(|value| !value.is_empty());
        let name = set(config.secret_ref).ok_or(SolveError::NoSecretRef)?;
        let namespace = set(config.secret_namespace);
        let key = set(config.secret_key);
        Ok(read_secret(
            self.kube.clone(),
            namespace
                .as_deref()
                .unwrap_or(&challenge.resource_namespace),
            &name,
            key.as_deref().unwrap_or(DEFAULT_SECRET_KEY),
        )
        .await?)
    }
}

impl DesecSolver {
    /// Keeps other calls from the record until the guard is dropped.
    async fn hold(&self, name: TxtName<'_>) -> OwnedMutexGuard<()> {
        self.locks
            .hold(format!("{}.{}", name.subname, name.zone))
            .await
    }
}

impl Solver for DesecSolver {
    type Error = SolveError;

    fn name(&self) -> &str {
        "desec"
    }

    /// Adds the value to the RRset, which may hold those of other challenges.
    async fn present(&self, challenge: &Challenge) -> Result<(), Self::Error> {
        let token = self.token(challenge).await?;
        let name = target(challenge)?;
        let api = Desec::new(&self.http, &self.endpoint, token.expose());
        let value = txt_value(&challenge.key);
        let _held = self.hold(name).await;

        match api.records(name).await.map_err(during("reading", name))? {
            None => api
                .create(name, &value)
                .await
                .map_err(during("creating", name))?,
            Some(records) if records.contains(&value) => return Ok(()),
            Some(mut records) => {
                records.push(value);
                api.replace(name, &records)
                    .await
                    .map_err(during("adding value to", name))?;
            }
        }

        info!(fqdn = challenge.resolved_fqdn, "presented challenge");
        Ok(())
    }

    /// Removes the value of this challenge only, and the RRset with its last value.
    async fn clean_up(&self, challenge: &Challenge) -> Result<(), Self::Error> {
        let token = self.token(challenge).await?;
        let name = target(challenge)?;
        let api = Desec::new(&self.http, &self.endpoint, token.expose());
        let value = txt_value(&challenge.key);
        let _held = self.hold(name).await;

        let found = api.records(name).await.map_err(during("reading", name))?;
        let Some(mut records) = found.filter(|records| records.contains(&value)) else {
            return Ok(());
        };
        records.retain(|record| *record != value);
        if records.is_empty() {
            api.delete(name).await.map_err(during("deleting", name))?;
        } else {
            api.replace(name, &records)
                .await
                .map_err(during("removing value from", name))?;
        }

        info!(fqdn = challenge.resolved_fqdn, "cleaned up challenge");
        Ok(())
    }
}

#[cfg(test)]
mod tests;
