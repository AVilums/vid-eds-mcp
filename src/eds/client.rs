use super::{Eds, Error};
use crate::{
    http::{Client, Method, Reply},
    swagger::Catalog,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{io, sync::Arc};

pub(super) const DEFAULT_JSON_LIMIT: usize = 2 * 1024 * 1024;

pub(super) const DOCUMENT_STATES: &str = "doc/states";
pub(super) const DOCUMENT_STATES_LIMIT: usize = 64 * 1024;

impl Eds {
    // The status command checks the authenticated endpoint without fetching Swagger.
    pub fn document_state_count(&self) -> Result<usize, Error> {
        #[derive(Deserialize)]
        struct DocumentState {
            #[serde(alias = "Key", alias = "key")]
            _id: i32,
            #[serde(alias = "Value", alias = "value")]
            _name: String,
        }

        let states: Vec<DocumentState> = self
            .authenticated(DOCUMENT_STATES)?
            .json(DOCUMENT_STATES_LIMIT)?;
        Ok(states.len())
    }

    pub fn catalog(&self) -> Result<Arc<Catalog>, Error> {
        let mut cache = self.catalog.lock().map_err(|_| Error::Swagger)?;
        if let Some(catalog) = cache.as_ref() {
            return Ok(Arc::clone(catalog));
        }
        let reply = self
            .http
            .send("/api/help/docs/default", None, Method::Get, 4 * 1024 * 1024)
            .map_err(|e| transport_error(e.kind(), Error::Swagger))?;
        match reply.status {
            200 => {}
            429 => return Err(Error::RateLimited(reply.retry_after_secs)),
            _ => return Err(Error::Swagger),
        }
        let catalog = Arc::new(Catalog::parse(&reply.body).ok_or(Error::Swagger)?);
        *cache = Some(Arc::clone(&catalog));
        Ok(catalog)
    }

    pub(super) fn authenticated(&self, path: &str) -> Result<EdsRequest<'_>, Error> {
        let key = self
            .settings
            .key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .ok_or(Error::MissingKey)?;
        Ok(EdsRequest {
            http: &self.http,
            path: format!("/api/{path}"),
            key,
        })
    }
}

// Intentionally no Debug implementation. Requests contain credentials.
pub(super) struct EdsRequest<'a> {
    http: &'a Client,
    pub(super) path: String,
    key: &'a str,
}

impl EdsRequest<'_> {
    pub(super) fn query(mut self, query: &impl Serialize) -> Result<Self, Error> {
        let encoded = serde_urlencoded::to_string(query).map_err(|_| Error::Request)?;
        self.path.push('?');
        self.path.push_str(&encoded);
        Ok(self)
    }

    pub(super) fn json<T: DeserializeOwned>(self, limit: usize) -> Result<T, Error> {
        let reply = self.get(limit)?;
        serde_json::from_slice(&reply.body).map_err(|_| Error::InvalidResponse)
    }

    pub(super) fn action(self, method: Method<'_>) -> Result<Reply, Error> {
        self.exchange(method, 64 * 1024)
    }

    pub(super) fn get(self, limit: usize) -> Result<Reply, Error> {
        self.exchange(Method::Get, limit)
    }

    fn exchange(self, method: Method<'_>, limit: usize) -> Result<Reply, Error> {
        let reply = self
            .http
            .send(&self.path, Some(self.key), method, limit)
            .map_err(|e| transport_error(e.kind(), Error::Request))?;
        match reply.status {
            200..=299 => Ok(reply),
            429 => Err(Error::RateLimited(reply.retry_after_secs)),
            code => Err(Error::Status(code)),
        }
    }
}

fn transport_error(kind: io::ErrorKind, fallback: Error) -> Error {
    use io::ErrorKind::*;
    match kind {
        TimedOut | WouldBlock if matches!(fallback, Error::Swagger) => Error::DiscoveryTimeout,
        TimedOut | WouldBlock => Error::Timeout,
        ConnectionRefused | ConnectionReset | ConnectionAborted | NotConnected | BrokenPipe
        | NetworkUnreachable | HostUnreachable | NetworkDown => Error::Connection,
        FileTooLarge => Error::TooLarge,
        _ => fallback,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/eds_client.rs"]
mod tests;
