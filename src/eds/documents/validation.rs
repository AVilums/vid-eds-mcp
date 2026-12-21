use super::{Eds, Error};
use serde::{Deserialize, Serialize};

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

#[derive(Serialize)]
pub(in crate::eds) struct ValidationResult {
    id: i32,
    request_accepted: bool,
    pending: bool,
    status_id: Option<i32>,
    status: Option<String>,
    validation: Option<Validation>,
    follow_up_error: Option<String>,
}

impl Eds {
    fn document_details(&self, id: i32) -> Result<DocumentDetails, Error> {
        let details: DocumentDetails = self.document_request(id)?.json()?;
        if details.id != id {
            return Err(Error::InvalidResponse);
        }
        Ok(details)
    }

    pub(in crate::eds) fn validate_document(&self, id: i32) -> Result<ValidationResult, Error> {
        if !self.settings.validation_enabled {
            return Err(Error::InvalidInput("Document validation is disabled"));
        }
        let before = self.document_details(id)?;
        // Despite using GET, this starts a job. Only the subsequent reads may repeat.
        let request = self.authenticated(&format!("doc/{id}/validate"))?;
        match request.send(64 * 1024) {
            Ok(reply) if reply.status == 202 => {}
            Err(Error::Status(code @ 400..=499)) => return Err(Error::Status(code)),
            _ => return Err(Error::ValidationUnknown),
        }

        let mut result = ValidationResult {
            id,
            request_accepted: true,
            pending: true,
            status_id: None,
            status: None,
            validation: None,
            follow_up_error: None,
        };
        let follow_up = super::poll(|| {
            let after = self.document_details(id)?;
            let fresh = fresh_result(&before, &after);
            result.status_id = Some(after.status_id);
            result.status = Some(after.status);
            if fresh {
                result.pending = false;
                result.validation = after.validation;
            }
            Ok(fresh)
        });
        result.follow_up_error = follow_up.err().map(|error| error.to_string());
        Ok(result)
    }
}

// VID gives no job ID. Only report a change to ready (0) or erroneous (1)
// or changed feedback in those states. Unchanged feedback may be stale.
fn fresh_result(before: &DocumentDetails, after: &DocumentDetails) -> bool {
    matches!(after.status_id, 0 | 1)
        && (after.status_id != before.status_id || after.validation != before.validation)
}

#[cfg(test)]
#[path = "../../../tests/unit/documents/validation.rs"]
mod tests;
