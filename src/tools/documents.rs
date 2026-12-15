use super::reply;
use crate::Server;
use crate::eds::DocumentQuery;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::{model::CallToolResult, tool, tool_router};

#[tool_router(router = documents_router, vis = "pub(crate)")]
impl Server {
    #[tool(
        annotations(read_only_hint = true),
        description = "List EDS document metadata for the configured taxpayer. Use next_offset with the same filters to request another page. A full final page may be followed by an empty page."
    )]
    async fn list_documents(&self, Parameters(input): Parameters<ListDocuments>) -> CallToolResult {
        reply(
            self.0
                .list_documents(DocumentQuery {
                    status_id: input.status_id,
                    document_type: input.document_type,
                    created_from: input.created_from,
                    created_until: input.created_until,
                    limit: input.limit.unwrap_or(10),
                    offset: input.offset.unwrap_or(0),
                })
                .await,
        )
    }

    #[tool(
        annotations(read_only_hint = true),
        description = "Get metadata, validation messages and VID replies for one EDS document by ID. Excludes declaration contents and attachments."
    )]
    async fn get_document(&self, Parameters(input): Parameters<GetDocument>) -> CallToolResult {
        reply(self.0.get_document(input.id).await)
    }

    #[tool(
        annotations(read_only_hint = true),
        description = "Read declaration fields in their original VID format by document ID. Automatically resolves the form version. Excludes attachment bytes. Some versions only support get_document metadata."
    )]
    async fn get_document_content(
        &self,
        Parameters(input): Parameters<GetDocument>,
    ) -> CallToolResult {
        reply(self.0.get_document_content(input.id).await)
    }

    #[tool(
        annotations(read_only_hint = true),
        description = "List EDS document status codes and their Latvian labels. Returns reference data only."
    )]
    async fn list_document_states(&self) -> CallToolResult {
        #[derive(serde::Serialize)]
        struct DocumentStates<T> {
            states: Vec<T>,
        }

        let result = self.0.list_document_states().await;
        reply(result.map(|states| DocumentStates { states }))
    }
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListDocuments {
    /// Resolve Latvian status labels using list_document_states.
    status_id: Option<i32>,
    /// VID document type code.
    document_type: Option<String>,
    /// Creation date lower bound, YYYY-MM-DD.
    created_from: Option<String>,
    /// Creation date upper bound, YYYY-MM-DD.
    created_until: Option<String>,
    /// Page size, defaults to 10.
    #[schemars(range(min = 1, max = 100))]
    limit: Option<i32>,
    /// Zero-based number of records to skip.
    #[schemars(range(min = 0))]
    offset: Option<i32>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetDocument {
    /// Document ID returned by list_documents.
    #[schemars(range(min = 1))]
    id: i32,
}
