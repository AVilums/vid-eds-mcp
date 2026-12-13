use super::reply;
use crate::Server;
use rmcp::{model::CallToolResult, tool, tool_router};

#[tool_router(router = documents_router, vis = "pub(crate)")]
impl Server {
    #[tool(
        annotations(read_only_hint = true),
        description = "List EDS document status codes and their Latvian labels. Returns reference data only."
    )]
    async fn list_document_states(&self) -> CallToolResult {
        reply(
            self.0
                .document_states()
                .await
                .map(|states| serde_json::json!({"states":states})),
        )
    }
}
