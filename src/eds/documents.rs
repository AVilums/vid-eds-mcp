//! Resolve the document version before reading its content or attachments.
use super::{
    Eds, Error,
    client::{DEFAULT_JSON_LIMIT, EdsRequest},
    routes,
};
use serde::Deserialize;
use serde_json::{Value, json};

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

impl Eds {
    pub(super) fn document_request(&self, id: i32) -> Result<EdsRequest<'_>, Error> {
        validate_document_id(id)?;
        self.authenticated(&format!("doc/{id}"))
    }

    pub(super) fn complete_document_details(&self, id: i32, data: &mut Value) -> Result<(), Error> {
        if data["Id"] != id {
            return Err(Error::InvalidResponse);
        }
        if data["DokumentaVersija"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
            && let Ok(version) = self.listed_document_version(id)
        {
            data["DokumentaVersija"] = json!(version)
        }
        Ok(())
    }

    fn listed_document_version(&self, id: i32) -> Result<String, Error> {
        validate_document_id(id)?;
        let documents: Vec<Document> = self
            .authenticated("doc")?
            .query(&[("id", id), ("atgrieztIerakstus", 1)])?
            .json(DEFAULT_JSON_LIMIT)?;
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
        let (version, request) = self.listed_form_request(id)?;
        let mut result = json!({"id":id,"version":version});
        result["content"] = request.content()?;
        Ok(result)
    }

    pub(super) fn listed_form_request(&self, id: i32) -> Result<(String, EdsRequest<'_>), Error> {
        let version = self.listed_document_version(id)?;
        let code = content_route(&version).ok_or(Error::InvalidInput(
            "No supported EDS content route for this version. Use GET /api/doc/{id} for metadata and feedback.",
        ))?;
        Ok((version, self.form_request(id, &code)?))
    }

    pub(super) fn form_request(&self, id: i32, code: &str) -> Result<EdsRequest<'_>, Error> {
        validate_document_id(id)?;
        // Local helpers and deletion derive the route from VID metadata.
        let catalog = self.catalog()?;
        let key = format!("GET /api/doc/{code}/{{id}}");
        let op = catalog.operations.get(&key).ok_or(Error::Swagger)?;
        if !catalog.content_contract(&op.spec, code) {
            return Err(Error::Swagger);
        }
        self.authenticated(&format!("doc/{code}/{id}"))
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

impl EdsRequest<'_> {
    pub(super) fn content(self) -> Result<Value, Error> {
        // Embedded files count towards the wire limit, but not the content returned to MCP.
        let mut bytes = self.get(FORM_LIMIT)?.body;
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

    pub(super) fn full_form(self) -> Result<Value, Error> {
        parse_form(&self.get(FORM_LIMIT)?.body)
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
