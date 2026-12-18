use super::GetDocument;
use crate::eds::{Attachment, Eds, Error};
use serde_json::{Value, json};

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::mcp::tools) struct GetAttachment {
    /// EDS document ID.
    #[schemars(range(min = 1))]
    id: i32,
    /// ID returned by list_document_attachments for this document.
    attachment_id: String,
}

pub(in crate::mcp::tools) fn list_document_attachments(
    eds: &Eds,
    input: GetDocument,
) -> Result<impl serde::Serialize, Error> {
    eds.list_document_attachments(input.id)
}

pub(in crate::mcp::tools) fn get_document_attachment(
    eds: &Eds,
    input: GetAttachment,
) -> Result<Attachment, Error> {
    eds.get_document_attachment(input.id, &input.attachment_id)
}

pub(in crate::mcp::tools) fn resource_result(mut file: Attachment) -> Result<Value, Error> {
    let blob = file.blob.take().ok_or(Error::InvalidResponse)?;
    let mut result = crate::mcp::tools::json_result(&file)?;
    let mut block = json!({"type": "resource", "resource": {
        "uri": format!("eds:///attachments/{}", file.attachment_id),
        "mimeType": "application/octet-stream"
    }});
    block["resource"]["blob"] = Value::String(blob);
    result["content"]
        .as_array_mut()
        .ok_or(Error::InvalidResponse)?
        .push(block);
    Ok(result)
}
