//! Resolve VID operations against their own catalog and cache only immutable schemas.
use super::{Eds, Error, Route, documents::UNSUPPORTED_CONTENT, queries};
use crate::swagger::{Catalog, Operation};
use serde_json::Value;

impl Catalog {
    pub fn access(&self, eds: &Eds, key: &str, op: &Operation) -> (&'static str, bool) {
        match Route::parse(key) {
            Route::Read => ("read", true),
            Route::Content(code) => ("read", self.content_contract(&op.spec, code)),
            Route::Unsupported => ("unsupported", false),
            action => (
                "action",
                action.action_enabled(eds) && self.input_schema(key).is_ok(),
            ),
        }
    }

    pub fn input_schema(&self, key: &str) -> Result<&Value, Error> {
        let op = self.operations.get(key).ok_or(Error::Swagger)?;
        op.input_schema
            .get_or_init(|| self.build_schema(key, &op.spec))
            .as_ref()
            .ok_or(Error::Swagger)
    }

    pub(super) fn content_schema(&self, code: &str) -> Result<&Value, Error> {
        let key = format!("GET /api/doc/{code}/{{id}}");
        let op = self.operations.get(&key).ok_or(UNSUPPORTED_CONTENT)?;
        if !self.content_contract(&op.spec, code) {
            return Err(Error::Swagger);
        }
        Ok(&op.spec["responses"]["200"]["schema"])
    }

    fn content_contract(&self, op: &Value, code: &str) -> bool {
        let reference = &op["responses"]["200"]["schema"]["$ref"];
        has_document_id(op)
            && model_matches(code, reference)
            && self.model(reference).is_some_and(|model| {
                model["type"] == "object" && model["properties"]["Id"]["type"] == "integer"
            })
    }

    fn build_schema(&self, key: &str, op: &Value) -> Option<Value> {
        match Route::parse(key) {
            Route::Draft(code) => {
                if !model_matches(code, &op["parameters"][0]["schema"]["$ref"])
                    || op["responses"]["201"]["schema"]["type"] != "integer"
                {
                    return None;
                }
                return self.body_schema(op, |key| {
                    matches!(key, "NmrKods" | "Id" | "UID" | "InformacijaPielasita")
                        || key.starts_with("Precizej")
                });
            }
            Route::Read => {}
            Route::Content(code) if self.content_contract(op, code) => {}
            Route::Validate if has_document_id(op) && op["responses"]["202"].is_object() => {}
            Route::Delete if has_document_id(op) && op["responses"]["204"].is_object() => {}
            _ => return None,
        }
        queries::schema(key, op).ok()
    }
}

fn model_matches(code: &str, reference: &Value) -> bool {
    reference
        .as_str()
        .and_then(|r| r.strip_prefix("#/definitions/"))
        .and_then(|name| name.split_once('.'))
        .is_some_and(|(namespace, name)| {
            namespace.eq_ignore_ascii_case(code) && !name.is_empty() && !name.contains(['/', '~'])
        })
}

fn has_document_id(op: &Value) -> bool {
    let Some([id]) = op["parameters"].as_array().map(Vec::as_slice) else {
        return false;
    };
    id["name"] == "id" && id["in"] == "path" && id["required"] == true && id["type"] == "integer"
}
