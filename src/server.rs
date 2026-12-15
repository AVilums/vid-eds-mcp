use crate::eds::Eds;
use rmcp::{
    ServerHandler,
    model::{Implementation, ServerCapabilities, ServerConfig},
    tool_handler,
};

#[derive(Clone)]
pub struct Server(pub(crate) Eds);

impl Server {
    fn tool_router() -> rmcp::handler::server::router::tool::ToolRouter<Self> {
        Self::catalogue_router()
            + Self::documents_router()
            + Self::reports_router()
            + Self::organization_router()
    }
    pub fn new(eds: Eds) -> Self {
        Self(eds)
    }
}

#[tool_handler]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(
            Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        )
    }
}
