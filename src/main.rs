mod config;
mod eds;
mod server;
mod tools;

use crate::{config::Settings, eds::Eds, server::Server};
use rmcp::{ServiceExt, transport::stdio};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::from_path(".env").ok();
    let server = Server::new(Eds::new(Settings::load())?);
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}
