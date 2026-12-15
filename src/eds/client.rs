use super::Error;
use crate::config::Settings;
use reqwest::{Client, RequestBuilder};
use serde::de::DeserializeOwned;
use std::{io::Read, sync::Arc, time::Duration};

pub(super) const DEFAULT_JSON_LIMIT: usize = 2 * 1024 * 1024;
pub(super) const DOCUMENT_STATES_LIMIT: usize = 64 * 1024;
const SPEC_LIMIT: usize = 16 * 1024 * 1024;

#[derive(Clone)]
pub struct Eds {
    http: Client,
    settings: Arc<Settings>,
}

impl Eds {
    pub fn new(settings: Settings) -> Result<Self, Error> {
        let http = Client::builder()
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| Error::Request)?;
        Ok(Self {
            http,
            settings: Arc::new(settings),
        })
    }

    pub(super) async fn specification(&self) -> Result<Vec<u8>, Error> {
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
        fetch(
            self.http
                .get("https://eds.vid.gov.lv/api/help/docs/default"),
            SPEC_LIMIT,
        )
        .await
    }

    pub(super) fn authenticated(&self, path: &str) -> Result<RequestBuilder, Error> {
        let key = self
            .settings
            .key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .ok_or(Error::MissingKey)?;
        Ok(self
            .http
            .get(format!("https://eds.vid.gov.lv/api/{path}"))
            .bearer_auth(key))
    }
}

pub(super) async fn fetch_json<T: DeserializeOwned>(
    request: RequestBuilder,
    limit: usize,
) -> Result<T, Error> {
    let bytes = fetch(request, limit).await?;
    serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)
}

async fn fetch(request: RequestBuilder, limit: usize) -> Result<Vec<u8>, Error> {
    let mut response = request
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|_| Error::Request)?;
    if !response.status().is_success() {
        return Err(Error::Status(response.status().as_u16()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Request)? {
        if bytes.len() + chunk.len() > limit {
            return Err(Error::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
