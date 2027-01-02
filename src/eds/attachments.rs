use super::{Eds, Error};
use crate::swagger::Catalog;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use ring::digest::{Context, SHA256};
use serde::Serialize;
use serde_json::Value;

const FILE_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Serialize)]
pub struct Attachment {
    pub attachment_id: String,
    filename: Option<String>,
    hash: Option<String>,
    size_bytes: Option<usize>,
    available: bool,
    #[serde(skip)]
    pub blob: Option<String>,
}

#[derive(Serialize)]
pub struct Attachments {
    id: i32,
    attachments: Vec<Attachment>,
}

impl Eds {
    pub fn list_document_attachments(&self, id: i32) -> Result<Attachments, Error> {
        let (_, code) = self.listed_form(id)?;
        let (schema, mut form) = self.full_form(id, &code)?;
        let attachments = collect(self.catalog()?, schema, &mut form)?;
        Ok(Attachments { id, attachments })
    }

    pub fn get_document_attachment(
        &self,
        id: i32,
        attachment_id: &str,
    ) -> Result<Attachment, Error> {
        if attachment_id.len() != 43
            || !attachment_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(Error::InvalidInput(
                "Use an attachment_id from local/attachments",
            ));
        }
        self.list_document_attachments(id)?.select(attachment_id)
    }
}

impl Attachments {
    fn select(self, attachment_id: &str) -> Result<Attachment, Error> {
        let file = self
            .attachments
            .into_iter()
            .find(|file| file.attachment_id == attachment_id)
            .ok_or(Error::InvalidInput(
                "Attachment missing or changed. List document attachments again",
            ))?;
        if file.blob.is_none() {
            return Err(Error::InvalidInput("EDS supplied only attachment metadata"));
        }
        if !file.available {
            return Err(Error::TooLarge);
        }
        Ok(file)
    }
}

#[derive(serde::Deserialize)]
struct FileData {
    #[serde(rename = "Nosaukums", alias = "FileName", alias = "DokDatnesNos")]
    filename: Option<String>,
    #[serde(rename = "Hash")]
    hash: Option<String>,
    #[serde(rename = "Saturs", alias = "FileContent")]
    blob: Option<String>,
}

impl FileData {
    fn attachment(self) -> Result<Attachment, Error> {
        let size_bytes = self
            .blob
            .as_ref()
            .map(|s| STANDARD.decode(s).map(|bytes| bytes.len()))
            .transpose()
            .map_err(|_| Error::InvalidResponse)?;
        // Bind selection to the file, even if a draft changes between calls.
        let mut digest = Context::new(&SHA256);
        digest.update(self.filename.as_deref().unwrap_or_default().as_bytes());
        digest.update(&[0]);
        if let Some(blob) = &self.blob {
            digest.update(blob.as_bytes());
        } else {
            digest.update(&[0]);
            digest.update(self.hash.as_deref().unwrap_or_default().as_bytes());
        }
        Ok(Attachment {
            attachment_id: URL_SAFE_NO_PAD.encode(digest.finish()),
            filename: self.filename,
            hash: self.hash,
            size_bytes,
            available: size_bytes.is_some_and(|n| n <= FILE_LIMIT),
            blob: self.blob,
        })
    }
}

fn collect(catalog: &Catalog, schema: &Value, form: &mut Value) -> Result<Vec<Attachment>, Error> {
    let mut files = Vec::new();
    catalog
        .filter_response(schema, form, &mut |model, row| {
            if matches!(
                model,
                "Shared.FileUpload.FileData"
                    | "Shared.FileUpload.FileDataWithContent"
                    | "Shared.AttachmentFiles.AttachmentFile"
                    | "Vid.Eds.BusinessLogic.DocTypeDefs.CommonVatRefund.VatRefoundAdditionalFile"
            ) {
                let file: FileData =
                    serde_json::from_value(Value::Object(std::mem::take(row))).ok()?;
                if file.filename.is_some() || file.hash.is_some() || file.blob.is_some() {
                    files.push(file.attachment().ok()?);
                }
            }
            Some(())
        })
        .ok_or(Error::InvalidResponse)?;
    Ok(files)
}

#[cfg(test)]
#[path = "../../tests/unit/documents/attachments.rs"]
mod tests;
