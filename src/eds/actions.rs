use super::{
    Eds, Error, Route,
    queries::{self, content_route},
    routes::{self, DELETE, DETAILS, DraftRoute, SUBMIT},
};
use crate::http::Reply;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    digest::{self, Digest, SHA256},
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

enum CheckedAction<'a> {
    Draft(DraftRoute<'a>, Vec<String>),
    Validate(i32),
    Review(Route<'a>, i32),
}

impl Eds {
    pub fn actions_enabled(&self) -> bool {
        let settings = &self.settings;
        settings.validation_enabled
            || settings.drafts_enabled
            || settings.submission_enabled
            || settings.deletion_enabled
    }

    fn check_action<'a>(&self, route: Route<'a>, data: &Value) -> Result<CheckedAction<'a>, Error> {
        match route {
            Route::Draft(draft) => Ok(CheckedAction::Draft(draft, self.check_draft(draft, data)?)),
            Route::Validate => Ok(CheckedAction::Validate(document_id(data)?)),
            Route::Submit | Route::Delete => Ok(CheckedAction::Review(route, document_id(data)?)),
            _ => Err(Error::InvalidInput("Unsupported action")),
        }
    }

    pub fn preview_action(&self, operation: &str, data: &Value) -> Result<Value, Error> {
        let route = Route::parse(operation);
        let enabled = route.action_enabled(self);
        let mut unresolved = Vec::new();
        let mut state = None;
        let summary = match self.check_action(route, data)? {
            CheckedAction::Draft(_, fields) => {
                unresolved = fields;
                json!({})
            }
            CheckedAction::Review(action, id) if enabled => {
                let (details, hash) = self.review_document(action, id)?;
                state = Some(hash);
                details
            }
            CheckedAction::Validate(id) | CheckedAction::Review(_, id) => json!({"id":id}),
        };
        let id = enabled
            .then(|| self.previews.issue(&binding(operation, data), state))
            .transpose()?;
        let mut result = json!({
            "operation":operation,
            "enabled":enabled,
            "preview_id":id,
            "summary":summary,
            "unresolved_required":unresolved,
            "field_count":data.as_object().map(|m|m.len()),
            "expires_in_seconds":PREVIEW_TTL.as_secs()
        });
        if !unresolved.is_empty() {
            result["warning"] = json!(routes::UNRESOLVED_WARNING);
        }
        Ok(result)
    }

    pub fn execute_action(
        &self,
        operation: &str,
        data: &Value,
        id: &str,
        confirm: bool,
    ) -> Result<Value, Error> {
        if !confirm {
            return Err(Error::InvalidInput(
                "Confirm the reviewed action before proceeding",
            ));
        }
        let route = Route::parse(operation);
        if !route.action_enabled(self) {
            return Err(Error::InvalidInput("Action disabled or unsupported"));
        }
        let action = self.check_action(route, data)?;
        let state = self.previews.consume(id, &binding(operation, data))?;
        match action {
            CheckedAction::Draft(draft, _) => self
                .create_draft(draft, &data.to_string())
                .map(|id| json!({"operation":operation,"id":id})),
            CheckedAction::Validate(id) => serde_json::to_value(self.validate_document(id)?)
                .map_err(|_| Error::InvalidResponse),
            CheckedAction::Review(route, id) => {
                let (before, current) = self.review_document(route, id)?;
                if state.as_ref().map(|d| d.as_ref()) != Some(current.as_ref()) {
                    return Err(Error::InvalidInput(
                        "Document changed. Review a new preview before confirming",
                    ));
                }
                self.apply_document_action(route, id, &before)
            }
        }
    }
}

fn binding(operation: &str, data: &Value) -> String {
    format!("{operation}\n{data}")
}

fn document_id(data: &Value) -> Result<i32, Error> {
    data["id"]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .filter(|n| *n > 0 && data.as_object().is_some_and(|m| m.len() == 1))
        .ok_or(Error::InvalidInput("Expected only a positive document id"))
}

const PREVIEW_TTL: Duration = Duration::from_secs(600);
const PREVIEW_CAPACITY: usize = 64;

// Retain no declaration data. A confirmation can be consumed only once,
// even when two HTTP clients race or the first request times out.
#[derive(Default)]
pub(super) struct Previews(Mutex<VecDeque<Review>>);

struct Review {
    id: String,
    created: Instant,
    hash: Digest,
    state: Option<Digest>,
}

impl Previews {
    fn issue(&self, body: &str, state: Option<Digest>) -> Result<String, Error> {
        let mut bytes = [0; 16];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| Error::Request)?;
        let id = URL_SAFE_NO_PAD.encode(bytes);
        let hash = digest::digest(&SHA256, body.as_bytes());
        let mut reviews = self.0.lock().map_err(|_| Error::Request)?;
        if reviews.len() == PREVIEW_CAPACITY {
            reviews.pop_front();
        }
        reviews.push_back(Review {
            id: id.clone(),
            created: Instant::now(),
            hash,
            state,
        });
        Ok(id)
    }

    fn consume(&self, id: &str, body: &str) -> Result<Option<Digest>, Error> {
        let hash = digest::digest(&SHA256, body.as_bytes());
        let mut reviews = self.0.lock().map_err(|_| Error::Request)?;
        let index = reviews
            .iter()
            .position(|r| {
                r.id == id && r.hash.as_ref() == hash.as_ref() && r.created.elapsed() < PREVIEW_TTL
            })
            .ok_or(Error::InvalidInput(
                "Preview expired, used or changed. Review a new preview before confirming",
            ))?;
        Ok(reviews.remove(index).and_then(|review| review.state))
    }
}

impl Eds {
    fn create_draft(&self, draft: DraftRoute<'_>, body: &str) -> Result<i32, Error> {
        let code = draft.code;
        if !self.settings.drafts_enabled {
            return Err(Error::InvalidInput(
                "Draft creation disabled or unsupported",
            ));
        }
        let request = self.authenticated(&format!("doc/{code}"))?;
        draft_result(request.post_json(body, 64 * 1024))
    }
}

fn draft_result(result: Result<Reply, Error>) -> Result<i32, Error> {
    match result {
        Ok(reply) if reply.status == 201 => serde_json::from_slice::<i32>(&reply.body)
            .ok()
            .filter(|id| *id > 0)
            .ok_or(Error::DraftUnknown),
        Err(Error::Status(409)) => Err(Error::DraftConflict),
        Err(Error::Status(code @ (400 | 401 | 403 | 429))) => Err(Error::Status(code)),
        _ => Err(Error::DraftUnknown),
    }
}

// Only follow-up reads may repeat after a 202 response.
fn poll(mut observe: impl FnMut() -> Result<bool, Error>) -> Result<(), Error> {
    for delay in [500, 1000, 1500] {
        std::thread::sleep(std::time::Duration::from_millis(delay));
        if observe()? {
            break;
        }
    }
    Ok(())
}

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
struct ValidationResult {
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

    fn validate_document(&self, id: i32) -> Result<ValidationResult, Error> {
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
        let follow_up = poll(|| {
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

// Submission and deletion bind approval to a fresh document snapshot.

impl Eds {
    fn review_document(&self, route: Route<'_>, id: i32) -> Result<(Value, Digest), Error> {
        let (op, permission, success) = match route {
            Route::Submit => (SUBMIT, "VarIesniegt", "202"),
            Route::Delete => (DELETE, "VarDzest", "204"),
            _ => return Err(Error::InvalidInput("Unsupported document action")),
        };
        let catalog = self.catalog()?;
        let action = catalog.operations.get(op).ok_or(Error::Swagger)?;
        let schema = queries::schema(op, action)?;
        if !action["responses"][success].is_object()
            || action["parameters"].as_array().is_none_or(|a| a.len() != 1)
        {
            return Err(Error::Swagger);
        }
        crate::swagger::validate(&schema, &json!({"id":id})).map_err(Error::Schema)?;
        let mut details = self.read(DETAILS, json!({"id":id}))?;
        if details[permission] != true {
            return Err(Error::InvalidInput(
                "VID does not mark this document eligible for the requested action",
            ));
        }
        let code = details["DokumentaVersija"]
            .as_str()
            .and_then(content_route)
            .ok_or(Error::InvalidResponse)?;
        let key = format!("GET /api/doc/{code}/{{id}}");
        if !catalog
            .operations
            .get(&key)
            .is_some_and(|op| routes::content_contract(&code, op, &catalog))
        {
            return Err(Error::Swagger);
        }
        // Compare the entire form including file bytes, without storing it in the preview.
        let form = self.form_request(id, &code)?.full_form()?;
        if form.as_object().is_none_or(|o| o.is_empty()) {
            return Err(Error::InvalidResponse);
        }
        let mut hash = digest::Context::new(&SHA256);
        hash.update(details.to_string().as_bytes());
        hash.update(form.to_string().as_bytes());
        for key in ["SanemtasAtbildes", "Papildinformacija"] {
            details
                .as_object_mut()
                .ok_or(Error::InvalidResponse)?
                .remove(key);
        }
        Ok((details, hash.finish()))
    }

    fn apply_document_action(
        &self,
        route: Route<'_>,
        id: i32,
        before: &Value,
    ) -> Result<Value, Error> {
        if !route.action_enabled(self) {
            return Err(Error::InvalidInput("Document action disabled"));
        }
        let response = match route {
            Route::Submit => self
                .authenticated(&format!("doc/{id}/submit"))?
                .send(64 * 1024),
            Route::Delete => self.document_request(id)?.delete(),
            _ => return Err(Error::InvalidInput("Unsupported document action")),
        };
        match response {
            Ok(r) if route == Route::Delete && r.status == 204 => {
                return Ok(json!({"operation":DELETE,"id":id,"deleted":true}));
            }
            Ok(r) if route == Route::Submit && r.status == 202 => (),
            Err(Error::Status(code @ (400 | 401 | 403 | 404 | 409 | 429))) => {
                return Err(Error::Status(code));
            }
            _ => return Err(Error::LifecycleUnknown),
        }
        // 202 only acknowledges the job. Surface observations without inferring VID acceptance.
        let mut result = json!({"operation":SUBMIT,"id":id,"request_accepted":true,"pending":true});
        let follow_up = poll(|| {
            let after = self.read(DETAILS, json!({"id":id}))?;
            for key in ["StatussId", "Statuss", "Iesniegts"] {
                result[key] = after[key].clone();
            }
            let submitted = after["Iesniegts"] != before["Iesniegts"]
                && after["Iesniegts"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty());
            result["pending"] = json!(!submitted);
            Ok(submitted)
        });
        if let Err(error) = follow_up {
            result["follow_up_error"] = json!(error.to_string());
        }
        Ok(result)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/documents/drafts.rs"]
mod draft_tests;
#[cfg(test)]
#[path = "../../tests/unit/previews.rs"]
mod preview_tests;
#[cfg(test)]
#[path = "../../tests/unit/documents/validation.rs"]
mod validation_tests;
