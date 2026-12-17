use crate::eds::{DocumentQuery, Eds, Error};
use serde::Serialize;

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ListDocuments {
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
pub(super) struct GetDocument {
    /// Document ID returned by list_documents.
    #[schemars(range(min = 1))]
    id: i32,
}

pub(super) fn list_documents(eds: &Eds, input: ListDocuments) -> Result<impl Serialize, Error> {
    eds.list_documents(DocumentQuery {
        status_id: input.status_id,
        document_type: input.document_type,
        created_from: input.created_from,
        created_until: input.created_until,
        limit: input.limit.unwrap_or(10),
        offset: input.offset.unwrap_or(0),
    })
}

pub(super) fn get_document(eds: &Eds, input: GetDocument) -> Result<impl Serialize, Error> {
    eds.get_document(input.id)
}

pub(super) fn get_document_content(eds: &Eds, input: GetDocument) -> Result<impl Serialize, Error> {
    eds.get_document_content(input.id)
}

pub(super) fn list_document_states(eds: &Eds, _: super::Empty) -> Result<impl Serialize, Error> {
    #[derive(serde::Serialize)]
    struct DocumentStates<T> {
        states: Vec<T>,
    }

    let result = eds.list_document_states();
    result.map(|states| DocumentStates { states })
}
