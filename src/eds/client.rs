use super::Error;
use crate::{
    config::Settings,
    http::{Client, Reply},
};
use serde::{Serialize, de::DeserializeOwned};
use std::io::{self, Read};

pub(super) const DEFAULT_JSON_LIMIT: usize = 2 * 1024 * 1024;
pub(super) const DOCUMENT_STATES_LIMIT: usize = 64 * 1024;
const SPEC_LIMIT: usize = 16 * 1024 * 1024;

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

    pub(super) fn specification(&self) -> Result<Vec<u8>, Error> {
        if let Some(path) = &self.settings.spec_file {
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .and_then(|file| file.take(SPEC_LIMIT as u64 + 1).read_to_end(&mut bytes))
                .map_err(|_| Error::Request)?;
            if bytes.len() > SPEC_LIMIT {
                return Err(Error::TooLarge);
            }
            return Ok(bytes);
        }
        body(self.http.get("/api/help/docs/default", None, SPEC_LIMIT))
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
}

pub(super) fn fetch_json<T: DeserializeOwned>(request: Get<'_>, limit: usize) -> Result<T, Error> {
    let bytes = body(request.http.get(&request.path, Some(request.key), limit))?;
    serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)
}

fn body(reply: io::Result<Reply>) -> Result<Vec<u8>, Error> {
    let reply = reply.map_err(|e| match e.kind() {
        io::ErrorKind::FileTooLarge => Error::TooLarge,
        _ => Error::Request,
    })?;
    match reply.status {
        200..=299 => Ok(reply.body),
        code => Err(Error::Status(code)),
    }
}
