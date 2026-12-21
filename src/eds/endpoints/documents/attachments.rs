use crate::eds::{Eds, Error};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use ring::digest::{Context, SHA256};
use serde::Serialize;
use serde_json::Value;

pub(super) const FORM_LIMIT: usize = 8 * 1024 * 1024;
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
        let (_, form) = self.document_form(id, FORM_LIMIT)?;
        let mut attachments = Vec::new();
        collect(form, &mut attachments)?;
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
    #[serde(rename = "Nosaukums", alias = "FileName")]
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

fn collect(value: Value, files: &mut Vec<Attachment>) -> Result<(), Error> {
    match value {
        Value::Array(items) => {
            for item in items {
                collect(item, files)?;
            }
        }
        Value::Object(fields) => {
            let vat = fields.contains_key("FileContent") || fields.contains_key("FileName");
            let standard = fields.contains_key("Saturs")
                || (fields.contains_key("Nosaukums")
                    && (fields.contains_key("UID") || fields.contains_key("Hash")));
            if vat || standard {
                let file: FileData = serde_json::from_value(Value::Object(fields))
                    .map_err(|_| Error::InvalidResponse)?;
                files.push(file.attachment()?);
            } else {
                for item in fields.into_values() {
                    collect(item, files)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../tests/unit/documents/attachments.rs"]
mod tests;
