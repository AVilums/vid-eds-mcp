use super::{Eds, Error, Route, operation::DraftRoute, previews::PREVIEW_TTL};
use serde_json::{Value, json};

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
            result["warning"] = json!(super::forms::WARNING);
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
