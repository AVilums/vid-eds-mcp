mod client;
mod endpoints;
mod error;

pub use client::Eds;
pub use endpoints::documents::DocumentQuery;
pub use endpoints::organization::OfficialQuery;
pub use endpoints::reports::TransactionQuery;
pub use error::Error;
