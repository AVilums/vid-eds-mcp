//! Resolve the document version before reading its content or attachments.
use super::{Eds, Error, client::DEFAULT_JSON_LIMIT, fields, routes};
use crate::swagger::Catalog;
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) const UNSUPPORTED_CONTENT: Error = Error::InvalidInput(
    "EDS does not expose content or attachments for this document version. Do not retry either helper. Use GET /api/doc/{id} for metadata and feedback.",
);
const FORM_LIMIT: usize = 8 * 1024 * 1024;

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

pub(super) fn document_path(id: i32) -> Result<String, Error> {
    validate_document_id(id)?;
    Ok(format!("doc/{id}"))
}

pub(super) fn enrich_document_list(
    catalog: &Catalog,
    expected_id: Option<&Value>,
    data: &mut Value,
) -> Result<(), Error> {
    for doc in data.as_array_mut().ok_or(Error::InvalidResponse)? {
        if expected_id.is_some_and(|id| doc["Id"] != *id) {
            return Err(Error::InvalidResponse);
        }
        let doc = doc.as_object_mut().ok_or(Error::InvalidResponse)?;
        let available = doc
            .get("DokumentaVersija")
            .and_then(Value::as_str)
            .and_then(content_route)
            .is_some_and(|code| catalog.content_schema(&code).is_ok());
        doc.insert("content_available".into(), Value::Bool(available));
    }
    Ok(())
}

impl Eds {
    pub(super) fn complete_document_details(&self, id: i32, data: &mut Value) -> Result<(), Error> {
        if data["Id"] != id {
            return Err(Error::InvalidResponse);
        }
        if data["DokumentaVersija"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
        {
            // Version lookup is optional, but callers must respect VID's retry delay.
            match self.listed_document_version(id) {
                Ok(version) => data["DokumentaVersija"] = json!(version),
                Err(error @ Error::RateLimited(_)) => return Err(error),
                Err(_) => {}
            }
        }
        Ok(())
    }

    fn listed_document_version(&self, id: i32) -> Result<String, Error> {
        validate_document_id(id)?;
        let path = format!("doc?id={id}&atgrieztIerakstus=1");
        let documents: Vec<Document> = self.get_json(&path, DEFAULT_JSON_LIMIT)?;
        let missing = Error::InvalidInput("No accessible EDS document with this ID");
        documents
            .into_iter()
            .find(|doc| doc.id == id)
            .ok_or(missing)?
            .version
            .filter(|v| !v.trim().is_empty())
            .ok_or(Error::InvalidResponse)
    }

    pub(super) fn listed_form(&self, id: i32) -> Result<(String, String), Error> {
        let version = self.listed_document_version(id)?;
        let code = content_route(&version).ok_or(UNSUPPORTED_CONTENT)?;
        Ok((version, code))
    }

    pub fn get_document_content(&self, id: i32) -> Result<Value, Error> {
        let (version, code) = self.listed_form(id)?;
        let content = self.content(id, &code)?;
        Ok(json!({"id":id,"version":version,"content":content}))
    }

    pub(super) fn content(&self, id: i32, code: &str) -> Result<Value, Error> {
        let (schema, mut form) = self.full_form(id, code)?;
        self.catalog()?
            .filter_response(schema, &mut form, &mut fields::form)
            .ok_or(Error::InvalidResponse)?;
        // The size limit applies after removing embedded files.
        if form.to_string().len() > DEFAULT_JSON_LIMIT {
            return Err(Error::TooLarge);
        }
        Ok(form)
    }

    // Deletion compares the original form, including fields hidden from the model.
    pub(super) fn full_form(&self, id: i32, code: &str) -> Result<(&Value, Value), Error> {
        validate_document_id(id)?;
        let schema = self.catalog()?.content_schema(code)?;
        let form: Value = self.get_json(&format!("doc/{code}/{id}"), FORM_LIMIT)?;
        if form["Id"] != id {
            return Err(Error::InvalidResponse);
        }
        Ok((schema, form))
    }
}

// Only derive a single versioned form segment. EDS also uses GET for actions.
pub(super) fn content_route(version: &str) -> Option<String> {
    let version = version.to_ascii_lowercase();
    let code = version.strip_prefix("dok").unwrap_or(&version);
    if code == "vatrefundapplication" {
        return Some("pvnav2".into());
    }

    routes::versioned(code).then(|| code.to_owned())
}

#[cfg(test)]
#[path = "../../tests/unit/documents/mod.rs"]
mod tests;
