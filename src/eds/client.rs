use super::{Eds, Error};
use crate::{
    http::{Client, Method, Reply},
    swagger::Catalog,
};
use serde::{Serialize, de::DeserializeOwned};
use std::{io, sync::Arc};

pub(super) const DEFAULT_JSON_LIMIT: usize = 2 * 1024 * 1024;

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

impl Eds {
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

    pub(super) fn json<T: DeserializeOwned>(self) -> Result<T, Error> {
        self.json_with_limit(DEFAULT_JSON_LIMIT)
    }

    pub(super) fn json_with_limit<T: DeserializeOwned>(self, limit: usize) -> Result<T, Error> {
        let reply = self.send(limit)?;
        serde_json::from_slice(&reply.body).map_err(|_| Error::InvalidResponse)
    }

    pub(super) fn send(self, limit: usize) -> Result<Reply, Error> {
        self.exchange(Method::Get, limit)
    }

    pub(super) fn post_json(self, body: &str, limit: usize) -> Result<Reply, Error> {
        self.exchange(Method::Post(body), limit)
    }

    pub(super) fn delete(self) -> Result<Reply, Error> {
        self.exchange(Method::Delete, 64 * 1024)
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

impl Eds {
    pub fn catalog(&self) -> Result<Arc<Catalog>, Error> {
        let mut cache = self.catalog.lock().map_err(|_| Error::Swagger)?;
        if let Some(catalog) = cache.as_ref() {
            return Ok(Arc::clone(catalog));
        }
        let reply = self
            .http
            .send("/api/help/docs/default", None, Method::Get, 4 * 1024 * 1024)
            .map_err(|e| transport_error(e.kind(), Error::Swagger))?;
        if reply.status == 429 {
            return Err(Error::RateLimited(reply.retry_after_secs));
        }
        if reply.status != 200 {
            return Err(Error::Swagger);
        }
        let catalog = Arc::new(Catalog::parse(&reply.body).ok_or(Error::Swagger)?);
        *cache = Some(Arc::clone(&catalog));
        Ok(catalog)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/eds_client.rs"]
mod tests;
