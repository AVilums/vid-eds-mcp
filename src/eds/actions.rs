use super::{
    Eds, Error,
    forms::{draft_code, excise},
};
use serde_json::{Value, json};

pub const VALIDATE: &str = "GET /api/doc/{id}/validate";
pub const SUBMIT: &str = "GET /api/doc/{id}/submit";
pub const DELETE: &str = "DELETE /api/doc/{id}";

pub fn document_action(op: &str) -> bool {
    matches!(op, VALIDATE | SUBMIT | DELETE)
}

impl Eds {
    pub fn actions_enabled(&self) -> bool {
        self.validation_enabled()
            || self.drafts_enabled()
            || self.settings.submission_enabled
            || self.settings.deletion_enabled
    }

    pub fn action_enabled(&self, op: &str) -> bool {
        match op {
            VALIDATE => self.validation_enabled(),
            SUBMIT => self.settings.submission_enabled,
            DELETE => self.settings.deletion_enabled,
            _ => draft_code(op).is_some() && self.drafts_enabled(),
        }
    }

    fn check_action(&self, op: &str, data: &Value) -> Result<Vec<String>, Error> {
        if document_action(op) {
            document_id(data)?;
            Ok(vec![])
        } else {
            self.check_draft(op, data)
        }
    }

    pub fn preview_action(&self, operation: &str, data: &Value) -> Result<Value, Error> {
        let unresolved = self.check_action(operation, data)?;
        let enabled = unresolved.is_empty() && self.action_enabled(operation);
        let mut summary = json!({});
        for key in [
            "id",
            "Gads",
            "TaksGads",
            "ParskGads",
            "Ceturksnis",
            "Menesis",
            "TaksMenesis",
            "ParskMen",
            "ParskCeturksnis",
        ] {
            if data[key].is_i64() {
                summary[key] = data[key].clone()
            }
        }
        if draft_code(operation).is_some_and(excise)
            && data["Datums"]
                .as_str()
                .is_some_and(crate::swagger::calendar_date)
        {
            summary["Datums"] = data["Datums"].clone();
        }
        if data["ParskMen"]
            .as_str()
            .is_some_and(|s| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()))
        {
            summary["ParskMen"] = data["ParskMen"].clone();
        }
        let state = if enabled && matches!(operation, SUBMIT | DELETE) {
            let (details, hash) = self.review_document(operation, document_id(data)?)?;
            summary = details;
            Some(hash)
        } else {
            None
        };
        let id = enabled
            .then(|| self.previews.issue(&binding(operation, data), state))
            .transpose()?;
        Ok(
            json!({"operation":operation,"enabled":enabled,"preview_id":id,"summary":summary,
            "unresolved_required":unresolved,"field_count":data.as_object().map(|m|m.len()),"expires_in_seconds":600}),
        )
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
        if !self.action_enabled(operation) {
            return Err(Error::InvalidInput("Action disabled or unsupported"));
        }
        if !self.check_action(operation, data)?.is_empty() {
            return Err(Error::InvalidInput(
                "Missing required field definitions in VID Swagger. Creation blocked",
            ));
        }
        let state = self.previews.consume(id, &binding(operation, data))?;
        if matches!(operation, SUBMIT | DELETE) {
            let doc = document_id(data)?;
            let (before, current) = self.review_document(operation, doc)?;
            if state.as_ref().map(|d| d.as_ref()) != Some(current.as_ref()) {
                return Err(Error::InvalidInput(
                    "Document changed. Review a new preview before confirming",
                ));
            }
            return self.apply_document_action(operation, doc, &before);
        }
        if operation == VALIDATE {
            return serde_json::to_value(self.validate_document(document_id(data)?)?)
                .map_err(|_| Error::InvalidResponse);
        }
        let code = draft_code(operation).ok_or(Error::InvalidInput("Unsupported draft"))?;
        self.create_draft(code, &data.to_string())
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
