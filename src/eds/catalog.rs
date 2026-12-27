//! Resolve VID operations against their own catalog and cache only immutable schemas.
use super::{Eds, Error, Route, queries};
use crate::swagger::{Catalog, Operation};
use serde_json::Value;

impl Catalog {
    pub fn summary(&self, eds: &Eds, key: &str, op: &Operation) -> Value {
        let mut result = self.metadata(eds, key, op, Route::parse(key));
        result["summary"] = Value::from(op.spec["summary"].as_str().unwrap_or_default());
        result
    }

    fn metadata(&self, eds: &Eds, key: &str, op: &Operation, route: Route<'_>) -> Value {
        let (kind, enabled) = match route {
            Route::Read => ("read", true),
            Route::Content(code) => ("read", self.content_contract(&op.spec, code)),
            Route::Unsupported => ("unsupported", false),
            route => (
                "action",
                route.action_enabled(eds) && self.schema_for(key, op).is_ok(),
            ),
        };
        serde_json::json!({
            "operation": key, "access": kind, "enabled": enabled
        })
    }

    pub fn describe(&self, eds: &Eds, key: &str) -> Result<Value, Error> {
        let op = self
            .operations
            .get(key)
            .ok_or(Error::InvalidInput("Unknown operation"))?;
        let route = Route::parse(key);
        let mut result = self.metadata(eds, key, op, route);
        result["summary"] = op.spec["summary"].clone();
        result["responses"] = op.spec["responses"].clone();
        if route != Route::Unsupported {
            let schema = self.schema_for(key, op)?;
            super::actions::draft_warnings(schema, &mut result);
            result["input_schema"] = schema.clone();
        }
        Ok(result)
    }

    pub fn input_schema(&self, key: &str) -> Result<&Value, Error> {
        let op = self.operations.get(key).ok_or(Error::Swagger)?;
        self.schema_for(key, op)
    }

    pub(super) fn schema_for<'a>(&self, key: &str, op: &'a Operation) -> Result<&'a Value, Error> {
        op.input_schema
            .get_or_init(|| self.build_schema(key, &op.spec))
            .as_ref()
            .ok_or(Error::Swagger)
    }

    pub(super) fn content_contract(&self, op: &Value, code: &str) -> bool {
        let model = &op["responses"]["200"]["schema"]["$ref"];
        has_document_id(op) && model_matches(code, model) && self.object_model(model)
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
