mod attachments;
mod drafts;
pub use drafts::Previews;
mod validation;

pub use attachments::Attachment;

use crate::eds::{
    Eds, Error,
    client::{DEFAULT_JSON_LIMIT, DOCUMENT_STATES_LIMIT, EdsRequest},
};
use serde::{Deserialize, Serialize};

fn validate_document_id(id: i32) -> Result<(), Error> {
    if id <= 0 {
        return Err(Error::InvalidInput("Document ID must be positive"));
    }
    Ok(())
}

#[derive(Deserialize)]
struct Document {
    #[serde(rename = "DokumentaVersija")]
    version: Option<String>,
    #[serde(rename = "Id")]
    id: i32,
}

#[derive(Deserialize)]
struct DocumentDetails {
    #[serde(rename = "Id")]
    id: i32,
    #[serde(rename = "StatussId")]
    status_id: i32,
    #[serde(rename = "Statuss")]
    status: String,
    #[serde(rename = "ParbaudesRezultats")]
    validation: Option<Validation>,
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

impl Eds {
    fn document_request(&self, id: i32) -> Result<EdsRequest<'_>, Error> {
        validate_document_id(id)?;
        self.authenticated(&format!("doc/{id}"))
    }

    fn document_details(&self, id: i32) -> Result<DocumentDetails, Error> {
        let details: DocumentDetails = self.document_request(id)?.json()?;
        if details.id != id {
            return Err(Error::InvalidResponse);
        }
        Ok(details)
    }

    pub(super) fn listed_document_version(&self, id: i32) -> Result<String, Error> {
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
}

#[derive(Deserialize, Serialize)]
pub struct DocumentState {
    #[serde(alias = "Key", alias = "key")]
    _id: i32,
    #[serde(alias = "Value", alias = "value")]
    _name: String,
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

pub(super) fn omit_file_data(value: &mut serde_json::Value) {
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
