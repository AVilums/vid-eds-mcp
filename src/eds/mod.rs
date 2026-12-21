mod actions;
pub mod operation;
pub use operation::Route;
mod client;
mod endpoints;
mod error;
pub mod forms;
mod previews;

pub use client::Eds;
pub use endpoints::{documents::Attachment, reads};
pub use error::Error;
