use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Empty {}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct GetDocument {
    /// Document ID returned by list_documents.
    #[schemars(range(min = 1))]
    pub(super) id: i32,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct GetAttachment {
    /// EDS document ID.
    #[schemars(range(min = 1))]
    pub(super) id: i32,
    /// ID returned by list_document_attachments for this document.
    pub(super) attachment_id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ValidateDocument {
    /// EDS document ID reviewed by the user.
    #[schemars(range(min = 1))]
    pub(super) id: i32,
    /// Set true only when the user explicitly requested validation of this ID.
    pub(super) confirm: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ListPositions {
    /// Case-insensitive substring of the Latvian title or code.
    pub(super) query: Option<String>,
    #[schemars(range(min = 0))]
    pub(super) offset: Option<i32>,
    /// Defaults to 25.
    #[schemars(range(min = 1, max = 100))]
    pub(super) limit: Option<i32>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ReportDate {
    /// Report date in YYYY-MM-DD format.
    pub(super) date: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Period {
    /// Start date in YYYY-MM-DD format.
    pub(super) period_from: String,
    /// End date in YYYY-MM-DD format.
    pub(super) period_until: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CreateMnV6Draft {
    /// Exact arguments used for preview_mnv6_draft.
    pub(super) form: crate::eds::MnV6,
    /// Single-use ID returned by preview_mnv6_draft on this server.
    pub(super) preview_id: String,
    /// True only after explicit user approval of this draft.
    pub(super) confirm: bool,
}
