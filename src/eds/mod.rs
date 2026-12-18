mod client;
mod endpoints;
mod error;

pub use client::Eds;
pub use endpoints::attachments::Attachment;
pub use endpoints::documents::DocumentQuery;
pub use endpoints::organization::OfficialQuery;
pub use endpoints::reports::{TaxBookQuery, TaxiQuery, TransactionQuery};
pub use error::Error;
