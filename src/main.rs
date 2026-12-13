use rmcp::{ServiceExt, transport::stdio};
use vid_eds_mcp::{Server, config::Settings, eds::Eds};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::from_path(".env").ok();
    let server = Server::new(Eds::new(Settings::load())?);
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}
