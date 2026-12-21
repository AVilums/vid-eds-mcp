mod client;
mod endpoints;
mod error;
pub mod forms;

pub use client::Eds;
pub use endpoints::documents::{Attachment, DocumentQuery};
pub use endpoints::organization::OfficialQuery;
pub use endpoints::reports::{TaxBookQuery, TaxiQuery, TransactionQuery};
pub use error::Error;
