//! Preview and execute explicitly approved VID actions.
use super::{
    Eds, Error, Route,
    documents::content_route,
    previews::{PREVIEW_TTL, binding},
    routes::{DELETE, DETAILS, VALIDATE},
};
use crate::{
    http::{Method, Reply},
    swagger::Catalog,
};
use ring::digest::{self, Digest, SHA256};
use serde::Deserialize;
use serde_json::{Value, json};

impl Eds {
    pub fn actions_enabled(&self) -> bool {
        let settings = &self.settings;
        settings.validation_enabled || settings.drafts_enabled || settings.deletion_enabled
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
                draft_warnings(schema, &mut result);
            }
            Route::Validate | Route::Delete => {
                let id = self.checked_document_id(enabled.then_some(operation), data)?;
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
            Route::Validate | Route::Delete => {
                let id = self.checked_document_id(Some(operation), data)?;
                if route == Route::Delete {
                    self.delete_document(id, state)
                } else {
                    self.validate_document(id)
                }
            }
            _ => Err(Error::InvalidInput("Unsupported action")),
        }
    }

    fn checked_document_id(&self, schema_key: Option<&str>, data: &Value) -> Result<i32, Error> {
        let id = i32::deserialize(&data["id"])
            .ok()
            .filter(|n| *n > 0 && data.as_object().is_some_and(|m| m.len() == 1))
            .ok_or(Error::InvalidInput("Expected only a positive document id"))?;
        if let Some(key) = schema_key {
            let catalog = self.catalog()?;
            crate::swagger::validate(catalog.input_schema(key)?, data).map_err(Error::Schema)?;
        }
        Ok(id)
    }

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

impl Catalog {
    fn check_draft(&self, key: &str, data: &Value) -> Result<&Value, Error> {
        let schema = self.input_schema(key)?;
        if data.as_object().is_none_or(|m| m.is_empty()) {
            return Err(Error::InvalidInput("Expected a nonempty declaration"));
        }
        crate::swagger::validate(schema, data).map_err(Error::Schema)?;
        Ok(schema)
    }
}

pub(super) fn draft_warnings(schema: &Value, result: &mut Value) {
    if let Some(fields) = schema.get("x-unresolved-required") {
        result["unresolved_required"] = fields.clone();
        result["warning"] = json!(
            "Swagger omits definitions for required fields. Review unresolved_required before confirming. VID may reject this draft."
        );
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

#[cfg(test)]
#[path = "../../tests/unit/documents/drafts.rs"]
mod draft_tests;
#[cfg(test)]
#[path = "../../tests/unit/documents/validation.rs"]
mod validation_tests;
