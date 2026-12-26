mod actions;
mod attachments;
mod client;
mod documents;
pub mod queries;
pub mod routes;

pub use attachments::Attachment;
pub use routes::Route;

use crate::{config::Settings, http::Client, swagger::Catalog};
use std::sync::{Arc, Mutex};

pub struct Eds {
    catalog: Mutex<Option<Arc<Catalog>>>,
    // The catalog is immutable for the lifetime of this client.
    draft_schemas: routes::DraftSchemas,
    previews: actions::Previews,
    http: Client,
    settings: Settings,
}

impl Eds {
    pub fn new(settings: Settings) -> Self {
        Self {
            catalog: Mutex::default(),
            draft_schemas: Default::default(),
            previews: actions::Previews::default(),
            http: Client::new("eds.vid.gov.lv"),
            settings,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Error {
    Schema(String),
    Swagger,
    InvalidInput(&'static str),
    DraftUnknown,
    DraftConflict,
    ValidationUnknown,
    DeletionUnknown,
    MissingKey,
    Request,
    DiscoveryTimeout,
    Timeout,
    Connection,
    Status(u16),
    RateLimited(Option<u64>),
    InvalidResponse,
    TooLarge,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Schema(message) => f.write_str(message),
            Self::Swagger => f.write_str("VID Swagger unavailable or unsupported. Retry discovery later"),
            Self::InvalidInput(message) => f.write_str(message),
            Self::DraftUnknown => f.write_str("Draft creation outcome unknown. Check execute_read GET /api/doc before creating another draft. Do not retry automatically"),
            Self::DraftConflict => f.write_str("EDS returned HTTP 409. Check execute_read GET /api/doc for an existing document for this period. Do not retry automatically"),
            Self::DeletionUnknown => f.write_str("Deletion outcome unknown. Check VID before further action. Never retry automatically. HTTP 403 cannot confirm deletion"),
            Self::ValidationUnknown => f.write_str(
                "Validation outcome unknown. Check execute_read GET /api/doc/{id} before requesting validation again",
            ),
            Self::MissingKey => f.write_str("Configure VID_EDS_KEY with a valid EDS bearer token"),
            Self::DiscoveryTimeout => f.write_str("Public VID Swagger download timed out. Retry list_operations later with the same query."),
            Self::Timeout => f.write_str("EDS request timed out. Check network connectivity and EDS availability."),
            Self::Connection => f.write_str("Could not establish or maintain a connection to EDS. Check network access to eds.vid.gov.lv."),
            Self::Request => f.write_str("EDS request failed"),
            Self::RateLimited(delay) => {
                f.write_str("EDS rate limit reached (HTTP 429). ")?;
                match delay {
                    Some(1) => f.write_str("Wait 1 second before retrying."),
                    Some(seconds) => write!(f, "Wait {seconds} seconds before retrying."),
                    None => f.write_str("Try again later."),
                }
            }
            Self::Status(401) => f.write_str("EDS returned HTTP 401. Check that the bearer token in VID_EDS_KEY is valid and has not expired."),
            Self::Status(403) => f.write_str("EDS returned HTTP 403. Check your EDS permissions for this operation."),
            Self::Status(code) => write!(f, "EDS returned HTTP {code}"),
            Self::InvalidResponse => f.write_str("Unexpected EDS response format"),
            Self::TooLarge => f.write_str("EDS response exceeded the size limit"),
        }
    }
}
impl std::error::Error for Error {}
