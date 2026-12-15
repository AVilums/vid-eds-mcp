use super::reply;
use crate::{Server, eds::OfficialQuery};
use rmcp::{handler::server::wrapper::Parameters, model::CallToolResult, tool, tool_router};

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListOfficials {
    #[schemars(length(max = 200))]
    name: Option<String>,
    /// Latvian position title.
    position: Option<String>,
    /// Defaults to true. Use false to include past appointments.
    current_only: Option<bool>,
    /// Zero-based offset. Use next_offset to continue.
    #[schemars(range(min = 0))]
    offset: Option<i32>,
    /// Defaults to 10.
    #[schemars(range(min = 1, max = 100))]
    limit: Option<i32>,
}

#[tool_router(router=organization_router,vis="pub(crate)")]
impl Server {
    #[tool(
        annotations(read_only_hint = true),
        description = "List registered EDS structural units (struktūrvienības) including registration numbers, types and addresses."
    )]
    async fn list_departments(&self) -> CallToolResult {
        reply(self.0.list_departments().await)
    }

    #[tool(
        annotations(read_only_hint = true),
        description = "List EDS officials (amatpersonas), their positions and appointment dates. Excludes personal identity codes. Requires permission to view officials."
    )]
    async fn list_officials(&self, Parameters(input): Parameters<ListOfficials>) -> CallToolResult {
        let query = OfficialQuery {
            name: input.name,
            position: input.position,
            current_only: input.current_only.unwrap_or(true),
            offset: input.offset.unwrap_or(0),
            limit: input.limit.unwrap_or(10),
        };
        reply(self.0.list_officials(query).await)
    }
}
