mod client;
mod endpoints;
mod error;
pub mod forms;

pub use client::Eds;
pub use endpoints::{documents::Attachment, reads};
pub use error::Error;
