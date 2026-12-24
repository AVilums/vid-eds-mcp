use super::{
    Eds, Error, Route,
    queries::content_route,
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
            Route::Validate | Route::Submit | Route::Delete => {
                let id = document_id(data)?;
                if route.action_enabled(self) {
                    let schema = route.document_action_schema(self.catalog()?.as_ref())?;
                    crate::swagger::validate(&schema, data).map_err(Error::Schema)?;
                }
                if route == Route::Validate {
                    Ok(CheckedAction::Validate(id))
                } else {
                    Ok(CheckedAction::Review(route, id))
                }
            }
            _ => Err(Error::InvalidInput("Unsupported action")),
        }
    }

    pub fn preview_action(&self, operation: &str, data: &Value) -> Result<Value, Error> {
        let route = Route::parse(operation);
        let enabled = route.action_enabled(self);
        let (summary, unresolved, state) = match self.check_action(route, data)? {
            CheckedAction::Draft(_, fields) => (json!({}), fields, None),
            CheckedAction::Review(action, id) if enabled => {
                let (details, hash) = self.review_document(action, id)?;
                (details, vec![], Some(hash))
            }
            CheckedAction::Validate(id) | CheckedAction::Review(_, id) => {
                (json!({"id":id}), vec![], None)
            }
        };
        let id = enabled
            .then(|| {
                self.previews
                    .issue(binding(operation, &data.to_string()), state)
            })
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
        let body = data.to_string();
        let state = self.previews.consume(id, binding(operation, &body))?;
        let action = self.check_action(route, data)?;
        match action {
            CheckedAction::Draft(draft, _) => self
                .create_draft(draft, &body)
                .map(|id| json!({"operation":operation,"id":id})),
            CheckedAction::Validate(id) => self.validate_document(id),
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

fn binding(operation: &str, body: &str) -> Digest {
    let mut hash = digest::Context::new(&SHA256);
    hash.update(operation.as_bytes());
    hash.update(b"\n");
    hash.update(body.as_bytes());
    hash.finish()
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
    fn issue(&self, hash: Digest, state: Option<Digest>) -> Result<String, Error> {
        let mut bytes = [0; 16];
        SystemRandom::new()
            .fill(&mut bytes)
            .map_err(|_| Error::Request)?;
        let id = URL_SAFE_NO_PAD.encode(bytes);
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

    fn consume(&self, id: &str, hash: Digest) -> Result<Option<Digest>, Error> {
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
        Err(e @ (Error::Status(400 | 401 | 403) | Error::RateLimited(_))) => Err(e),
        _ => Err(Error::DraftUnknown),
    }
}

// Only follow-up reads may repeat after a 202 response.
fn poll(mut result: Value, mut observe: impl FnMut(&mut Value) -> Result<bool, Error>) -> Value {
    result["request_accepted"] = json!(true);
    result["pending"] = json!(true);
    for delay in [500, 1000, 1500] {
        std::thread::sleep(Duration::from_millis(delay));
        match observe(&mut result) {
            Ok(false) => continue,
            Ok(true) => result["pending"] = json!(false),
            Err(error) => result["follow_up_error"] = json!(error.to_string()),
        }
        break;
    }
    result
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

impl Eds {
    fn document_details(&self, id: i32) -> Result<DocumentDetails, Error> {
        let details: DocumentDetails = self.document_request(id)?.json()?;
        if details.id != id {
            return Err(Error::InvalidResponse);
        }
        Ok(details)
    }

    fn validate_document(&self, id: i32) -> Result<Value, Error> {
        if !self.settings.validation_enabled {
            return Err(Error::InvalidInput("Document validation is disabled"));
        }
        let before = self.document_details(id)?;
        // Despite using GET, this starts a job. Only the subsequent reads may repeat.
        let request = self.authenticated(&format!("doc/{id}/validate"))?;
        match request.send(64 * 1024) {
            Ok(reply) if reply.status == 202 => {}
            Err(e @ (Error::Status(400..=499) | Error::RateLimited(_))) => return Err(e),
            _ => return Err(Error::ValidationUnknown),
        }

        let result = json!({
            "id":id, "status_id":null, "status":null,
            "validation":null, "follow_up_error":null
        });
        Ok(poll(result, |result| {
            let after = self.document_details(id)?;
            let fresh = fresh_result(&before, &after);
            result["status_id"] = json!(after.status_id);
            result["status"] = Value::String(after.status);
            if fresh {
                result["validation"] = json!(after.validation);
            }
            Ok(fresh)
        }))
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
        let permission = match route {
            Route::Submit => "VarIesniegt",
            Route::Delete => "VarDzest",
            _ => return Err(Error::InvalidInput("Unsupported document action")),
        };
        let catalog = self.catalog()?;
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
            Err(e @ (Error::Status(400 | 401 | 403 | 404 | 409) | Error::RateLimited(_))) => {
                return Err(e);
            }
            _ => return Err(Error::LifecycleUnknown),
        }
        // 202 only acknowledges the job. Surface observations without inferring VID acceptance.
        Ok(poll(json!({"operation":SUBMIT,"id":id}), |result| {
            let after = self.read(DETAILS, json!({"id":id}))?;
            for key in ["StatussId", "Statuss", "Iesniegts"] {
                result[key] = after[key].clone();
            }
            Ok(after["Iesniegts"] != before["Iesniegts"]
                && after["Iesniegts"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty()))
        }))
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
