use super::{Eds, Error};
use crate::{
    http::{Method, Reply},
    swagger::Catalog,
};
use serde::{Deserialize, de::DeserializeOwned};
use std::io;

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

        let states: Vec<DocumentState> = self.get_json(DOCUMENT_STATES, DOCUMENT_STATES_LIMIT)?;
        Ok(states.len())
    }

    pub fn catalog(&self) -> Result<&Catalog, Error> {
        // Share one successful discovery. A failed download leaves the cell empty.
        self.catalog.get_or_try_init(|| {
            let reply = self
                .http
                .send("/api/help/docs/default", None, Method::Get, 4 * 1024 * 1024)
                .map_err(|e| transport_error(e.kind(), Error::Swagger))?;
            match reply.status {
                200 => Catalog::parse(&reply.body).ok_or(Error::Swagger),
                429 => Err(Error::RateLimited(reply.retry_after_secs)),
                _ => Err(Error::Swagger),
            }
        })
    }

    pub(super) fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        limit: usize,
    ) -> Result<T, Error> {
        let reply = self.request(path, Method::Get, limit)?;
        serde_json::from_slice(&reply.body).map_err(|_| Error::InvalidResponse)
    }

    pub(super) fn request(
        &self,
        path: &str,
        method: Method<'_>,
        limit: usize,
    ) -> Result<Reply, Error> {
        let key = self
            .settings
            .key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .ok_or(Error::MissingKey)?;
        let reply = self
            .http
            .send(&format!("/api/{path}"), Some(key), method, limit)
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
