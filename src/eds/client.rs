use super::Error;
use crate::{
    config::Settings,
    http::{Client, Reply},
};
use serde::{Serialize, de::DeserializeOwned};
use std::io;

pub(super) const DEFAULT_JSON_LIMIT: usize = 2 * 1024 * 1024;
pub(super) const DOCUMENT_STATES_LIMIT: usize = 64 * 1024;

pub struct Eds {
    http: Client,
    settings: Settings,
}

impl Eds {
    pub fn new(settings: Settings) -> Self {
        Self {
            http: Client::new("eds.vid.gov.lv"),
            settings,
        }
    }

    pub fn validation_enabled(&self) -> bool {
        self.settings.validation_enabled
    }

    pub(super) fn authenticated(&self, path: &str) -> Result<Get<'_>, Error> {
        let key = self
            .settings
            .key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .ok_or(Error::MissingKey)?;
        Ok(Get {
            http: &self.http,
            path: format!("/api/{path}"),
            key,
        })
    }
}

// Intentionally no Debug implementation. Requests contain credentials.
pub(super) struct Get<'a> {
    http: &'a Client,
    pub(super) path: String,
    key: &'a str,
}

impl Get<'_> {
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
        let reply = self
            .http
            .get(&self.path, Some(self.key), limit)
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
