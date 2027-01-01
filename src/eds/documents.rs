//! Resolve the document version before reading its content or attachments.
use super::{Eds, Error, client::DEFAULT_JSON_LIMIT, routes};
use crate::{http::Method, swagger::Catalog};
use serde::Deserialize;
use serde_json::{Value, json};

const UNSUPPORTED_CONTENT: Error = Error::InvalidInput(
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

pub(super) fn enrich_document_list(catalog: &Catalog, data: &mut Value) -> Result<(), Error> {
    for doc in data.as_array_mut().ok_or(Error::InvalidResponse)? {
        let doc = doc.as_object_mut().ok_or(Error::InvalidResponse)?;
        let available = doc
            .get("DokumentaVersija")
            .and_then(Value::as_str)
            .and_then(content_route)
            .is_some_and(|code| catalog.check_content_route(&code).is_ok());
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

    pub fn get_document_content(&self, id: i32) -> Result<Value, Error> {
        let (version, path) = self.listed_form_path(id)?;
        let mut result = json!({"id":id,"version":version});
        result["content"] = self.content(&path)?;
        Ok(result)
    }

    pub(super) fn listed_form_path(&self, id: i32) -> Result<(String, String), Error> {
        let version = self.listed_document_version(id)?;
        let code = content_route(&version).ok_or(UNSUPPORTED_CONTENT)?;
        Ok((version, self.form_path(id, &code)?))
    }

    pub(super) fn form_path(&self, id: i32, code: &str) -> Result<String, Error> {
        validate_document_id(id)?;
        // Local helpers and deletion derive the route from VID metadata.
        let catalog = self.catalog()?;
        let key = format!("GET /api/doc/{code}/{{id}}");
        let op = catalog.operations.get(&key).ok_or(UNSUPPORTED_CONTENT)?;
        if !catalog.content_contract(&op.spec, code) {
            return Err(Error::Swagger);
        }
        Ok(format!("doc/{code}/{id}"))
    }

    pub(super) fn content(&self, path: &str) -> Result<Value, Error> {
        // Embedded files count towards the wire limit, but not the content returned to MCP.
        let mut bytes = self.request(path, Method::Get, FORM_LIMIT)?.body;
        let mut form = parse_form(&bytes)?;
        omit_file_data(&mut form);
        // Reuse the download buffer for the compact JSON size check.
        bytes.clear();
        serde_json::to_writer(&mut bytes, &form).map_err(|_| Error::InvalidResponse)?;
        if bytes.len() > DEFAULT_JSON_LIMIT {
            return Err(Error::TooLarge);
        }
        Ok(form)
    }

    pub(super) fn full_form(&self, path: &str) -> Result<Value, Error> {
        parse_form(&self.request(path, Method::Get, FORM_LIMIT)?.body)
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

fn omit_file_data(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.remove("Saturs");
            fields.remove("FileContent");
            fields.values_mut().for_each(omit_file_data);
        }
        Value::Array(items) => items.iter_mut().for_each(omit_file_data),
        _ => {}
    }
}

fn parse_form(bytes: &[u8]) -> Result<Value, Error> {
    let form: Value = serde_json::from_slice(bytes).map_err(|_| Error::InvalidResponse)?;
    if !form.is_object() {
        return Err(Error::InvalidResponse);
    }
    Ok(form)
}

#[cfg(test)]
#[path = "../../tests/unit/documents/mod.rs"]
mod tests;
