use crate::eds::{
    Eds, Error,
    client::{DEFAULT_JSON_LIMIT, DOCUMENT_STATES_LIMIT, fetch_json},
};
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
            super::validate_date(date)?;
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
}

#[derive(Deserialize, Serialize)]
pub struct DocumentDetails {
    #[serde(flatten)]
    document: Document,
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
        fetch_json(self.document_request(id)?, DEFAULT_JSON_LIMIT).await
    }

    fn documents_request(&self, query: &DocumentQuery) -> Result<reqwest::RequestBuilder, Error> {
        query.validate()?;
        Ok(self.authenticated("doc")?.query(query))
    }

    pub async fn list_documents(&self, query: DocumentQuery) -> Result<DocumentPage, Error> {
        let documents = fetch_json(self.documents_request(&query)?, DEFAULT_JSON_LIMIT).await?;
        document_page(documents, &query)
    }
}

fn document_page(documents: Vec<Document>, query: &DocumentQuery) -> Result<DocumentPage, Error> {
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

    pub async fn list_document_states(&self) -> Result<Vec<DocumentState>, Error> {
        fetch_json(self.states_request()?, DOCUMENT_STATES_LIMIT).await
    }
}

// Only version-specific content GETs from docs/swagger.json. EDS also uses GET for submission.
const CONTENT_ROUTES: &[&str] = &[
    "aamv1",
    "anav6",
    "andv3",
    "andv5",
    "anecv3",
    "anecv4",
    "aniav3",
    "ankbv2",
    "ankbv3",
    "ankbv4",
    "annv3",
    "annv4",
    "annv5",
    "annv6",
    "antv2",
    "antv3",
    "antv4",
    "apdrgpv3",
    "apdrgpv4",
    "apdrkgpv3",
    "apdrkgpv4",
    "asprv1",
    "bgpv4",
    "bkgpv4",
    "bnagpv3",
    "bnagpv4",
    "dac7v1",
    "ddzv3",
    "ddzv4",
    "ddzv5",
    "dk1v3",
    "dkv4",
    "dkv5",
    "dkv6",
    "drnv4",
    "dzav2",
    "fsndv1",
    "gdv3",
    "gdv4",
    "hksv1",
    "idijv2",
    "iikv1",
    "ikgpv2",
    "inrv2",
    "inrv3",
    "kvkiv1",
    "mmkv1",
    "mnv4",
    "mnv5",
    "mnv6",
    "ninav2",
    "ninav3",
    "nltivndv4",
    "pfpiskv3",
    "pfpiskv4",
    "ppinv1",
    "pvn3v3",
    "pvnav2",
    "pvngv2",
    "pvnsv3",
    "pvnv6",
    "pvnv7",
    "rogpv3",
    "smecpv1",
    "tnav2",
    "tnav3",
    "tsrnv1",
    "uienv5",
    "uinniv2",
    "vasv2",
    "zdnv3",
    "zpsv1",
    "zslv1",
];

fn content_route(version: &str) -> Option<&'static str> {
    let code = version.to_ascii_lowercase();
    let code = code.strip_prefix("dok").unwrap_or(&code);
    if code == "vatrefundapplication" {
        return Some("pvnav2");
    }
    CONTENT_ROUTES.iter().copied().find(|route| *route == code)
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
    pub async fn get_document_content(&self, id: i32) -> Result<DocumentContent, Error> {
        if id <= 0 {
            return Err(Error::InvalidInput("Document ID must be positive"));
        }
        // VID may omit the version on /doc/{id} even when the list includes it.
        let lookup = self
            .authenticated("doc")?
            .query(&[("id", id), ("atgrieztIerakstus", 1)]);
        let documents: Vec<Document> = fetch_json(lookup, DEFAULT_JSON_LIMIT).await?;
        let document =
            documents
                .into_iter()
                .find(|doc| doc.id == id)
                .ok_or(Error::InvalidInput(
                    "No accessible EDS document with this ID",
                ))?;
        let version = document.version.ok_or(Error::InvalidResponse)?;
        let route = content_route(&version).ok_or(Error::InvalidInput(
            "No supported EDS content route for this version. Use get_document for metadata and feedback.",
        ))?;
        let request = self.authenticated(&format!("doc/{route}/{id}"))?;
        let mut content: serde_json::Value = fetch_json(request, DEFAULT_JSON_LIMIT).await?;
        if !content.is_object() {
            return Err(Error::InvalidResponse);
        }
        omit_file_data(&mut content);
        Ok(DocumentContent {
            id,
            version,
            content,
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/documents.rs"]
mod tests;
