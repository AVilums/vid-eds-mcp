use super::{Eds, Error, Route};
use serde_json::{Value, json};

impl Eds {
    pub fn actions_enabled(&self) -> bool {
        self.validation_enabled()
            || self.drafts_enabled()
            || self.settings.submission_enabled
            || self.settings.deletion_enabled
    }

    fn check_action(&self, route: Route<'_>, data: &Value) -> Result<Vec<String>, Error> {
        match route {
            Route::Draft(draft) => self.check_draft(draft, data),
            Route::Validate | Route::Submit | Route::Delete => {
                document_id(data)?;
                Ok(vec![])
            }
            _ => Err(Error::InvalidInput("Unsupported action")),
        }
    }

    pub fn preview_action(&self, operation: &str, data: &Value) -> Result<Value, Error> {
        let route = Route::parse(operation);
        let unresolved = self.check_action(route, data)?;
        let enabled = route.action_enabled(self);
        let mut summary = if matches!(route, Route::Draft(_)) {
            json!({})
        } else {
            json!({"id":data["id"]})
        };
        let state = if enabled && matches!(route, Route::Submit | Route::Delete) {
            let (details, hash) = self.review_document(route, document_id(data)?)?;
            summary = details;
            Some(hash)
        } else {
            None
        };
        let id = enabled
            .then(|| self.previews.issue(&binding(operation, data), state))
            .transpose()?;
        let mut result = json!({
            "operation":operation,"enabled":enabled,"preview_id":id,"summary":summary,
            "unresolved_required":unresolved,"field_count":data.as_object().map(|m|m.len()),"expires_in_seconds":600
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
        self.check_action(route, data)?;
        let state = self.previews.consume(id, &binding(operation, data))?;
        if matches!(route, Route::Submit | Route::Delete) {
            let doc = document_id(data)?;
            let (before, current) = self.review_document(route, doc)?;
            if state.as_ref().map(|d| d.as_ref()) != Some(current.as_ref()) {
                return Err(Error::InvalidInput(
                    "Document changed. Review a new preview before confirming",
                ));
            }
            return self.apply_document_action(route, doc, &before);
        }
        if route == Route::Validate {
            return serde_json::to_value(self.validate_document(document_id(data)?)?)
                .map_err(|_| Error::InvalidResponse);
        }
        let Route::Draft(draft) = route else {
            return Err(Error::InvalidInput("Unsupported draft"));
        };
        self.create_draft(draft, &data.to_string())
            .map(|draft| json!({"operation":operation,"id":draft.id}))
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
