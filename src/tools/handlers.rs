use super::inputs::{Empty, ListPositions, ReportDate, ValidateDocument};
use crate::eds::{Attachment, Eds, Error};
use serde::Serialize;
use serde_json::{Value, json};

pub(super) fn list_document_states(eds: &Eds, _: Empty) -> Result<impl Serialize, Error> {
    #[derive(Serialize)]
    struct DocumentStates<T> {
        states: Vec<T>,
    }

    Ok(DocumentStates {
        states: eds.list_document_states()?,
    })
}

pub(super) fn resource_result(mut file: Attachment) -> Result<Value, Error> {
    let blob = file.blob.take().ok_or(Error::InvalidResponse)?;
    let mut result = super::json_result(&file)?;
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

pub(super) fn validate_document(
    eds: &Eds,
    input: ValidateDocument,
) -> Result<impl Serialize, Error> {
    if !input.confirm {
        return Err(Error::InvalidInput(
            "Confirm validation for this document before proceeding",
        ));
    }
    eds.validate_document(input.id)
}

pub(super) fn list_official_positions(
    eds: &Eds,
    input: ListPositions,
) -> Result<impl Serialize, Error> {
    eds.list_official_positions(
        input.query.as_deref().unwrap_or_default(),
        input.offset.unwrap_or(0),
        input.limit.unwrap_or(25),
    )
}

pub(super) fn get_budget_payment_status(
    eds: &Eds,
    input: ReportDate,
) -> Result<impl Serialize, Error> {
    #[derive(Serialize)]
    struct DatedReport<T> {
        date: String,
        report: T,
    }

    let date = input.date;
    let report = eds.get_budget_payment_status(&date)?;
    Ok(DatedReport { date, report })
}

pub(super) fn create_mnv6_draft(
    eds: &Eds,
    input: super::inputs::CreateMnV6Draft,
) -> Result<impl Serialize, Error> {
    if !input.confirm {
        return Err(Error::InvalidInput(
            "Confirm creation of the reviewed draft before proceeding",
        ));
    }
    eds.create_mnv6_draft(input.form, &input.preview_id)
}
