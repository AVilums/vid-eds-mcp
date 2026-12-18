use super::{DocumentDetails, Eds, Error, Validation};
use serde::Serialize;
use std::{thread, time::Duration};

#[derive(Serialize)]
pub struct ValidationResult {
    id: i32,
    request_accepted: bool,
    pending: bool,
    status_id: Option<i32>,
    status: Option<String>,
    validation: Option<Validation>,
    follow_up_error: Option<String>,
}

impl Eds {
    pub fn validate_document(&self, id: i32) -> Result<ValidationResult, Error> {
        if !self.validation_enabled() {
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
        for delay in [500, 1000, 1500] {
            thread::sleep(Duration::from_millis(delay));
            match self.document_details(id) {
                Ok(after) => {
                    result.status_id = Some(after.document.status_id);
                    result.status = Some(after.document.status.clone());
                    if fresh_result(&before, &after) {
                        result.pending = false;
                        result.validation = after.validation;
                        break;
                    }
                }
                Err(error) => {
                    result.follow_up_error = Some(error.to_string());
                    break;
                }
            }
        }
        Ok(result)
    }
}

// VID gives no job ID. Only report a change to ready (0) or erroneous (1)
// or changed feedback in those states. Unchanged feedback may be stale.
fn fresh_result(before: &DocumentDetails, after: &DocumentDetails) -> bool {
    matches!(after.document.status_id, 0 | 1)
        && (after.document.status_id != before.document.status_id
            || after.validation != before.validation)
}

#[cfg(test)]
#[path = "../../../../tests/unit/documents/validation.rs"]
mod tests;
