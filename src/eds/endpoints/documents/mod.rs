mod attachments;
mod drafts;
pub use drafts::Previews;
mod validation;

pub use attachments::Attachment;

use super::{default_limit, deserialize_limit, deserialize_offset};
use crate::eds::{
    Eds, Error,
    client::{DEFAULT_JSON_LIMIT, DOCUMENT_STATES_LIMIT, EdsRequest},
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ListDocuments")]
pub struct DocumentQuery {
    /// Match a single EDS document by ID.
    #[schemars(range(min = 1))]
    id: Option<i32>,
    /// Resolve Latvian status labels using list_document_states.
    #[serde(rename(serialize = "statussId"))]
    status_id: Option<i32>,
    /// VID document type code.
    #[serde(rename(serialize = "dokumentaVeidsKods"))]
    document_type: Option<String>,
    /// Creation date lower bound, YYYY-MM-DD.
    #[serde(rename(serialize = "izveidotsNo"))]
    created_from: Option<String>,
    /// Creation date upper bound, YYYY-MM-DD.
    #[serde(rename(serialize = "izveidotsLidz"))]
    created_until: Option<String>,
    /// Submission date lower bound, YYYY-MM-DD.
    #[serde(rename(serialize = "iesniegtsNo"))]
    submitted_from: Option<String>,
    /// Submission date upper bound, YYYY-MM-DD.
    #[serde(rename(serialize = "iesniegtsLidz"))]
    submitted_until: Option<String>,
    /// Start of the tax period covered by the document, YYYY-MM-DD.
    #[serde(rename(serialize = "periodsNo"))]
    period_from: Option<String>,
    /// End of the tax period covered by the document, YYYY-MM-DD.
    #[serde(rename(serialize = "periodsLidz"))]
    period_until: Option<String>,
    /// Page size, defaults to 10.
    #[schemars(!default, with = "Option<i32>", range(min = 1, max = 100))]
    #[serde(rename(serialize = "atgrieztIerakstus"))]
    #[serde(default = "default_limit", deserialize_with = "deserialize_limit")]
    limit: i32,
    /// Zero-based number of records to skip.
    #[schemars(!default, with = "Option<i32>", range(min = 0))]
    #[serde(rename(serialize = "izlaistIerakstus"))]
    #[serde(default, deserialize_with = "deserialize_offset")]
    offset: i32,
}

fn validate_document_id(id: i32) -> Result<(), Error> {
    if id <= 0 {
        return Err(Error::InvalidInput("Document ID must be positive"));
    }
    Ok(())
}

impl DocumentQuery {
    fn validate(&self) -> Result<(), Error> {
        super::validate_page(self.offset, self.limit)?;
        if let Some(id) = self.id {
            validate_document_id(id)?;
        }
        if self
            .document_type
            .as_ref()
            .is_some_and(|s| s.trim().is_empty())
        {
            return Err(Error::InvalidInput(
                "Provide a document type code or omit document_type",
            ));
        }
        super::validate_date_range(
            self.created_from.as_deref(),
            self.created_until.as_deref(),
            "created_from must be on or before created_until",
        )?;
        super::validate_date_range(
            self.submitted_from.as_deref(),
            self.submitted_until.as_deref(),
            "submitted_from must be on or before submitted_until",
        )?;
        super::validate_date_range(
            self.period_from.as_deref(),
            self.period_until.as_deref(),
            "period_from must be on or before period_until",
        )
    }
}

#[derive(Deserialize, Serialize)]
struct Document {
    #[serde(alias = "DokumentaVersija")]
    version: Option<String>,
    #[serde(alias = "Id")]
    id: i32,
    #[serde(alias = "DokumentaVeids")]
    document_type: String,
    #[serde(alias = "Izveidots")]
    created_at: String,
    #[serde(alias = "Iesniegts")]
    submitted_at: Option<String>,
    #[serde(alias = "PeriodsNo")]
    period_from: Option<String>,
    #[serde(alias = "PeriodsLidz")]
    period_until: Option<String>,
    #[serde(alias = "StatussId")]
    status_id: i32,
    #[serde(alias = "Statuss")]
    status: String,
    #[serde(alias = "IrBridinajumi")]
    has_warnings: bool,
    #[serde(alias = "VarIesniegt")]
    can_submit: Option<bool>,
    #[serde(alias = "VarDzest")]
    can_delete: Option<bool>,
    #[serde(alias = "IrSanemtasAtbildes")]
    has_responses: Option<bool>,
    #[serde(alias = "Papildinformacija")]
    additional_info: Option<String>,
    #[serde(alias = "Arhivets")]
    archived: Option<bool>,
}

#[derive(Deserialize, Serialize)]
pub struct DocumentDetails {
    #[serde(flatten)]
    document: Document,
    #[serde(alias = "ParbaudesRezultats")]
    validation: Option<Validation>,
    #[serde(alias = "SanemtasAtbildes")]
    responses: Option<Vec<Response>>,
}

#[derive(Deserialize, Serialize, PartialEq)]
struct Validation {
    #[serde(alias = "Kluda")]
    errors: Option<Vec<String>>,
    #[serde(alias = "Bridinajums")]
    warnings: Option<Vec<String>>,
    #[serde(alias = "Informacija")]
    information: Option<Vec<String>>,
    #[serde(alias = "Apstiprinajums")]
    confirmations: Option<Vec<String>>,
}

#[derive(Deserialize, Serialize)]
struct Response {
    #[serde(alias = "Tips")]
    kind: Option<String>,
    #[serde(alias = "Datums")]
    date: Option<String>,
    #[serde(alias = "Teksts")]
    text: Option<String>,
}

#[derive(Serialize)]
pub struct DocumentPage {
    documents: Vec<Document>,
    next_offset: Option<i32>,
}

impl Eds {
    fn document_request(&self, id: i32) -> Result<EdsRequest<'_>, Error> {
        validate_document_id(id)?;
        self.authenticated(&format!("doc/{id}"))
    }

    fn document_details(&self, id: i32) -> Result<DocumentDetails, Error> {
        let details: DocumentDetails = self.document_request(id)?.json()?;
        if details.document.id != id {
            return Err(Error::InvalidResponse);
        }
        Ok(details)
    }

    pub fn get_document(&self, id: i32) -> Result<DocumentDetails, Error> {
        let mut details = self.document_details(id)?;
        // VID sometimes supplies the version only in the list. Keep the details if that lookup fails.
        if details
            .document
            .version
            .as_deref()
            .is_none_or(|v| v.trim().is_empty())
        {
            details.document.version = self.listed_document_version(id).ok();
        }
        Ok(details)
    }

    fn listed_document_version(&self, id: i32) -> Result<String, Error> {
        validate_document_id(id)?;
        let documents: Vec<Document> = self
            .authenticated("doc")?
            .query(&[("id", id), ("atgrieztIerakstus", 1)])?
            .json()?;
        let document =
            documents
                .into_iter()
                .find(|doc| doc.id == id)
                .ok_or(Error::InvalidInput(
                    "No accessible EDS document with this ID",
                ))?;
        document
            .version
            .filter(|v| !v.trim().is_empty())
            .ok_or(Error::InvalidResponse)
    }

    fn documents_request(&self, query: &DocumentQuery) -> Result<EdsRequest<'_>, Error> {
        query.validate()?;
        self.authenticated("doc")?.query(query)
    }

    pub fn list_documents(&self, query: DocumentQuery) -> Result<DocumentPage, Error> {
        let documents: Vec<Document> = self.documents_request(&query)?.json()?;
        Ok(DocumentPage {
            next_offset: super::next_offset(documents.len(), query.offset, query.limit)?,
            documents,
        })
    }
}

#[derive(Deserialize, Serialize)]
pub struct DocumentState {
    #[serde(alias = "Key", alias = "key")]
    pub id: i32,
    #[serde(alias = "Value", alias = "value")]
    pub name: String,
}

impl Eds {
    fn states_request(&self) -> Result<EdsRequest<'_>, Error> {
        self.authenticated("doc/states")
    }

    pub fn list_document_states(&self) -> Result<Vec<DocumentState>, Error> {
        self.states_request()?
            .json_with_limit(DOCUMENT_STATES_LIMIT)
    }
}

// Only derive a single versioned form segment. EDS also uses GET for actions.
fn content_route(version: &str) -> Option<String> {
    let version = version.to_ascii_lowercase();
    let code = version.strip_prefix("dok").unwrap_or(&version);
    if code == "vatrefundapplication" {
        return Some("pvnav2".into());
    }

    let (form, revision) = code.rsplit_once('v')?;
    if !form.starts_with(|c: char| c.is_ascii_lowercase())
        || !form.bytes().all(|b| b.is_ascii_alphanumeric())
        || revision.is_empty()
        || revision.starts_with('0')
        || !revision.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(code.to_owned())
}

#[derive(Serialize)]
pub struct DocumentContent {
    id: i32,
    version: String,
    content: serde_json::Value,
}

fn omit_file_data(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(fields) => {
            fields.remove("Saturs");
            fields.remove("FileContent");
            fields.values_mut().for_each(omit_file_data);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(omit_file_data),
        _ => {}
    }
}

impl Eds {
    pub fn versioned_content(&self, code: &str, id: i32) -> Result<DocumentContent, Error> {
        validate_document_id(id)?;
        let mut content: serde_json::Value =
            self.authenticated(&format!("doc/{code}/{id}"))?.json()?;
        if !content.is_object() {
            return Err(Error::InvalidResponse);
        }
        omit_file_data(&mut content);
        Ok(DocumentContent {
            id,
            version: code.into(),
            content,
        })
    }

    pub fn get_document_content(&self, id: i32) -> Result<DocumentContent, Error> {
        let (version, mut content) = self.document_form(id, DEFAULT_JSON_LIMIT)?;
        omit_file_data(&mut content);
        Ok(DocumentContent {
            id,
            version,
            content,
        })
    }

    fn document_form(&self, id: i32, limit: usize) -> Result<(String, serde_json::Value), Error> {
        let version = self.listed_document_version(id)?;
        let route = content_route(&version).ok_or(Error::InvalidInput(
            "No supported EDS content route for this version. Use GET /api/doc/{id} for metadata and feedback.",
        ))?;
        let content: serde_json::Value = self
            .authenticated(&format!("doc/{route}/{id}"))?
            .json_with_limit(limit)?;
        if !content.is_object() {
            return Err(Error::InvalidResponse);
        }
        Ok((version, content))
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/documents/mod.rs"]
mod tests;
