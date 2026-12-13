use super::reply;
use crate::Server;
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Search {
    query: Option<String>,
    offset: Option<usize>,
}

#[tool_router(router = catalogue_router, vis = "pub(crate)")]
impl Server {
    #[tool(
        annotations(read_only_hint = true),
        description = "Search VID EDS Swagger GET paths and summaries. Returns up to 25 matches from a zero-based offset. Does not execute the listed operations or access taxpayer records."
    )]
    async fn list_get_operations(&self, Parameters(input): Parameters<Search>) -> CallToolResult {
        reply(
            self.0
                .list_get_operations(
                    input.query.as_deref().unwrap_or_default(),
                    input.offset.unwrap_or_default(),
                )
                .await,
        )
    }
}
