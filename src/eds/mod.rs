mod actions;
mod attachments;
mod catalog;
mod client;
mod documents;
mod fields;
mod previews;
mod queries;
mod routes;

pub use actions::draft_warnings;
pub use attachments::Attachment;
pub use routes::Route;

use crate::{config::Settings, http::Client, swagger::Catalog};
use once_cell::sync::OnceCell;

pub struct Eds {
    catalog: OnceCell<Catalog>,
    previews: previews::Previews,
    http: Client,
    settings: Settings,
}

impl Eds {
    pub fn new(settings: Settings) -> Self {
        Self {
            catalog: OnceCell::new(),
            previews: previews::Previews::default(),
            http: Client::new(),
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
        f.write_str(match self {
            Self::Schema(message) => message,
            Self::Swagger => "VID Swagger unavailable or unsupported. Retry discovery later",
            Self::InvalidInput(message) => message,
            Self::DraftUnknown => "Draft creation outcome unknown. Check execute_read GET /api/doc before creating another draft. Do not retry automatically",
            Self::DraftConflict => "EDS returned HTTP 409. Check execute_read GET /api/doc for an existing document for this period. Do not retry automatically",
            Self::DeletionUnknown => "Deletion outcome unknown. Check VID before further action. Never retry automatically. HTTP 403 cannot confirm deletion",
            Self::ValidationUnknown => "Validation outcome unknown. Check execute_read GET /api/doc/{id} before requesting validation again",
            Self::MissingKey => "VID_EDS_KEY is missing. Do not retry authenticated requests until the server is configured. Keep the token out of chat.",
            Self::DiscoveryTimeout => "Public VID Swagger download timed out. Retry discovery later.",
            Self::Timeout => "EDS request timed out. Check network connectivity and EDS availability.",
            Self::Connection => "Could not establish or maintain a connection to EDS. Check network access to eds.vid.gov.lv.",
            Self::Request => "EDS request failed",
            Self::RateLimited(delay) => {
                f.write_str("EDS rate limit reached (HTTP 429). ")?;
                return match delay {
                    Some(1) => f.write_str("Wait 1 second before retrying."),
                    Some(seconds) => write!(f, "Wait {seconds} seconds before retrying."),
                    None => f.write_str("Try again later."),
                }
            }
            Self::Status(401) => "EDS returned HTTP 401. Check that the bearer token in VID_EDS_KEY is valid and has not expired.",
            Self::Status(403) => "EDS returned HTTP 403. Check your EDS permissions for this operation.",
            Self::Status(code) => return write!(f, "EDS returned HTTP {code}"),
            Self::InvalidResponse => "Unexpected EDS response format",
            Self::TooLarge => "EDS response exceeded the size limit",
        })
    }
}
impl std::error::Error for Error {}
