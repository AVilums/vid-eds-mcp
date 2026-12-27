use super::{
    Eds, Error, Route,
    documents::content_route,
    routes::{self, DELETE, DETAILS, VALIDATE},
};
use crate::http::{Method, Reply};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    digest::{self, Digest, SHA256},
    rand::{SecureRandom, SystemRandom},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

impl Eds {
    pub fn actions_enabled(&self) -> bool {
        let settings = &self.settings;
        settings.validation_enabled || settings.drafts_enabled || settings.deletion_enabled
    }

    fn checked_document_id(&self, key: &str, data: &Value, enabled: bool) -> Result<i32, Error> {
        let id = i32::deserialize(&data["id"])
            .ok()
            .filter(|n| *n > 0 && data.as_object().is_some_and(|m| m.len() == 1))
            .ok_or(Error::InvalidInput("Expected only a positive document id"))?;
        if enabled {
            let catalog = self.catalog()?;
            crate::swagger::validate(catalog.input_schema(key)?, data).map_err(Error::Schema)?;
        }
        Ok(id)
    }

    pub fn preview_action(&self, operation: &str, data: &Value) -> Result<Value, Error> {
        let route = Route::parse(operation);
        let enabled = route.action_enabled(self);
        let mut result = json!({
            "operation":operation,
            "enabled":enabled,
            "preview_id":null,
            "summary":{},
            "unresolved_required":[],
            "field_count":data.as_object().map(|m|m.len()),
            "expires_in_seconds":PREVIEW_TTL.as_secs()
        });
        let mut state = None;
        match route {
            Route::Draft(_) => {
                let catalog = self.catalog()?;
                let schema = catalog.check_draft(operation, data)?;
                routes::draft_warnings(schema, &mut result);
            }
            Route::Validate | Route::Delete => {
                let id = self.checked_document_id(operation, data, enabled)?;
                if enabled && route == Route::Delete {
                    let (details, hash) = self.review_deletion(id)?;
                    result["summary"] = details;
                    state = Some(hash);
                } else {
                    result["summary"] = json!({"id":id});
                }
            }
            _ => return Err(Error::InvalidInput("Unsupported action")),
        }
        if enabled {
            let hash = binding(operation, &data.to_string());
            result["preview_id"] = Value::String(self.previews.issue(hash, state)?);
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
        match route {
            Route::Draft(code) => {
                self.catalog()?.check_draft(operation, data)?;
                let request = self.authenticated(&format!("doc/{code}"))?;
                let id = draft_result(request.action(Method::Post(&body)))?;
                Ok(json!({"operation":operation,"id":id}))
            }
            Route::Validate => {
                self.validate_document(self.checked_document_id(VALIDATE, data, true)?)
            }
            Route::Delete => {
                self.delete_document(self.checked_document_id(DELETE, data, true)?, state)
            }
            _ => Err(Error::InvalidInput("Unsupported action")),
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

impl Eds {
    fn validate_document(&self, id: i32) -> Result<Value, Error> {
        if !self.settings.validation_enabled {
            return Err(Error::InvalidInput("Document validation is disabled"));
        }
        self.read(DETAILS, json!({"id": id}))?;
        // This GET starts a job. VID gives no job ID to correlate later feedback.
        let request = self.authenticated(&format!("doc/{id}/validate"))?;
        match request.action(Method::Get) {
            Ok(reply) if reply.status == 202 => Ok(json!({
                "operation": VALIDATE, "id": id, "request_accepted": true, "pending": true,
                "follow_up": {"operation": DETAILS, "input": {"id": id}}
            })),
            Err(e @ (Error::Status(400..=499) | Error::RateLimited(_))) => Err(e),
            _ => Err(Error::ValidationUnknown),
        }
    }

    // Bind deletion approval to a fresh document snapshot.
    fn review_deletion(&self, id: i32) -> Result<(Value, Digest), Error> {
        let mut details = self.read(DETAILS, json!({"id":id}))?;
        if details["VarDzest"] != true {
            return Err(Error::InvalidInput(
                "VID does not mark this document eligible for deletion",
            ));
        }
        let code = details["DokumentaVersija"]
            .as_str()
            .and_then(content_route)
            .ok_or(Error::InvalidResponse)?;
        // Compare the entire form including file bytes, without storing it in the preview.
        let form = self.form_request(id, &code)?.full_form()?;
        if form.as_object().is_none_or(|o| o.is_empty()) {
            return Err(Error::InvalidResponse);
        }
        let mut hash = digest::Context::new(&SHA256);
        hash.update(details.to_string().as_bytes());
        hash.update(form.to_string().as_bytes());
        let fields = details.as_object_mut().ok_or(Error::InvalidResponse)?;
        fields.remove("SanemtasAtbildes");
        fields.remove("Papildinformacija");
        Ok((details, hash.finish()))
    }

    fn delete_document(&self, id: i32, reviewed: Option<Digest>) -> Result<Value, Error> {
        if !self.settings.deletion_enabled {
            return Err(Error::InvalidInput("Document deletion disabled"));
        }
        let (_, current) = self.review_deletion(id)?;
        if reviewed.is_none_or(|hash| hash.as_ref() != current.as_ref()) {
            return Err(Error::InvalidInput(
                "Document changed. Review a new preview before confirming",
            ));
        }
        match self.document_request(id)?.action(Method::Delete) {
            Ok(reply) if reply.status == 204 => {
                Ok(json!({"operation":DELETE,"id":id,"deleted":true}))
            }
            Err(e @ (Error::Status(400 | 401 | 403 | 404 | 409) | Error::RateLimited(_))) => Err(e),
            _ => Err(Error::DeletionUnknown),
        }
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
