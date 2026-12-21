use super::Error;
use super::previews::Previews;
use crate::swagger::Catalog;
use crate::{
    config::Settings,
    http::{Client, Method, Reply},
};
use serde::{Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, OnceLock};

pub(super) const DEFAULT_JSON_LIMIT: usize = 2 * 1024 * 1024;
pub(super) const DOCUMENT_STATES_LIMIT: usize = 64 * 1024;

pub struct Eds {
    catalog: Mutex<Option<Arc<Catalog>>>,
    // The catalog is immutable for the lifetime of this client.
    pub(super) draft_schemas: BTreeMap<&'static str, OnceLock<Result<serde_json::Value, Error>>>,
    pub(super) previews: Previews,
    http: Client,
    pub(super) settings: Settings,
}

impl Eds {
    pub fn new(settings: Settings) -> Self {
        Self {
            catalog: Mutex::default(),
            draft_schemas: super::forms::FORMS
                .iter()
                .map(|&code| (code, OnceLock::new()))
                .collect(),
            previews: Previews::default(),
            http: Client::new("eds.vid.gov.lv"),
            settings,
        }
    }

    pub fn drafts_enabled(&self) -> bool {
        self.settings.drafts_enabled
    }

    pub fn validation_enabled(&self) -> bool {
        self.settings.validation_enabled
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
            .map_err(|e| match e.kind() {
                io::ErrorKind::FileTooLarge => Error::TooLarge,
                _ => Error::Request,
            })?;
        match reply.status {
            200..=299 => Ok(reply),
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
            .map_err(|_| Error::Swagger)?;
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
