use crate::eds::{Eds, Error, client::fetch};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct DocumentQuery {
    #[serde(rename = "statussId")]
    pub status_id: Option<i32>,
    #[serde(rename = "dokumentaVeidsKods")]
    pub document_type: Option<String>,
    #[serde(rename = "izveidotsNo")]
    pub created_from: Option<String>,
    #[serde(rename = "izveidotsLidz")]
    pub created_until: Option<String>,
    #[serde(rename = "atgrieztIerakstus")]
    pub limit: i32,
    #[serde(rename = "izlaistIerakstus")]
    pub offset: i32,
}

impl DocumentQuery {
    fn validate(&self) -> Result<(), Error> {
        if !(1..=100).contains(&self.limit)
            || self.offset < 0
            || self.offset.checked_add(self.limit).is_none()
        {
            return Err(Error::InvalidInput(
                "Use limit 1–100 and a nonnegative offset within the EDS page range",
            ));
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
        for date in [&self.created_from, &self.created_until]
            .into_iter()
            .flatten()
        {
            if date.len() != 10 || date.parse::<chrono::NaiveDate>().is_err() {
                return Err(Error::InvalidInput("Use valid YYYY-MM-DD creation dates"));
            }
        }
        if let (Some(from), Some(until)) = (&self.created_from, &self.created_until)
            && from > until
        {
            return Err(Error::InvalidInput(
                "created_from must be on or before created_until",
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
struct Document {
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
}

#[derive(Deserialize, Serialize)]
pub struct DocumentDetails {
    #[serde(flatten)]
    document: Document,
    #[serde(alias = "DokumentaVersija")]
    version: Option<String>,
    #[serde(alias = "Arhivets")]
    archived: Option<bool>,
    #[serde(alias = "ParbaudesRezultats")]
    validation: Option<Validation>,
    #[serde(alias = "SanemtasAtbildes")]
    responses: Option<Vec<Response>>,
}

#[derive(Deserialize, Serialize)]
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
    fn document_request(&self, id: i32) -> Result<reqwest::RequestBuilder, Error> {
        if id <= 0 {
            return Err(Error::InvalidInput("Document ID must be positive"));
        }
        self.authenticated(&format!("doc/{id}"))
    }

    pub async fn get_document(&self, id: i32) -> Result<DocumentDetails, Error> {
        let bytes = fetch(self.document_request(id)?, 2 * 1024 * 1024).await?;
        serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)
    }

    fn documents_request(&self, query: &DocumentQuery) -> Result<reqwest::RequestBuilder, Error> {
        query.validate()?;
        Ok(self.authenticated("doc")?.query(query))
    }

    pub async fn list_documents(&self, query: DocumentQuery) -> Result<DocumentPage, Error> {
        let bytes = fetch(self.documents_request(&query)?, 2 * 1024 * 1024).await?;
        decode_page(&bytes, &query)
    }
}

fn decode_page(bytes: &[u8], query: &DocumentQuery) -> Result<DocumentPage, Error> {
    let documents: Vec<Document> =
        serde_json::from_slice(bytes).map_err(|_| Error::InvalidResponse)?;
    if documents.len() > query.limit as usize {
        return Err(Error::InvalidResponse);
    }
    let next_offset = (documents.len() == query.limit as usize).then(|| query.offset + query.limit);
    Ok(DocumentPage {
        documents,
        next_offset,
    })
}

#[derive(Deserialize, Serialize)]
pub struct DocumentState {
    #[serde(alias = "Key", alias = "key")]
    pub id: i32,
    #[serde(alias = "Value", alias = "value")]
    pub name: String,
}

impl Eds {
    fn states_request(&self) -> Result<reqwest::RequestBuilder, Error> {
        self.authenticated("doc/states")
    }

    pub async fn document_states(&self) -> Result<Vec<DocumentState>, Error> {
        let bytes = fetch(self.states_request()?, 64 * 1024).await?;
        decode(&bytes)
    }
}

fn decode(bytes: &[u8]) -> Result<Vec<DocumentState>, Error> {
    serde_json::from_slice(bytes).map_err(|_| Error::InvalidResponse)
}

#[cfg(test)]
#[path = "../../../tests/unit/documents.rs"]
mod tests;
