use super::{Eds, Error};
use crate::swagger::Catalog;
use serde_json::Value;

pub(super) const VALIDATE: &str = "GET /api/doc/{id}/validate";
pub(super) const DETAILS: &str = "GET /api/doc/{id}";
pub(super) const DELETE: &str = "DELETE /api/doc/{id}";

pub(super) const POSITIONS: &str = "GET /api/officials/positions";
pub(super) const PAYMENTS: &str = "GET /api/reports/paymenttransactions";
pub(super) const TAXI: &str = "GET /api/reports/taxicarriages";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Route<'a> {
    Read,
    Content(&'a str),
    Draft(&'a str),
    Validate,
    Delete,
    Unsupported,
}

impl<'a> Route<'a> {
    // VID uses GET for actions too. Discovery alone never grants access.
    pub fn parse(key: &'a str) -> Self {
        match key {
            VALIDATE => Self::Validate,
            DELETE => Self::Delete,
            "GET /api/doc"
            | DETAILS
            | "GET /api/doc/states"
            | "GET /api/departments"
            | "GET /api/officials"
            | POSITIONS
            | PAYMENTS
            | TAXI
            | "GET /api/reports/budgetpaymentstatus"
            | "GET /api/reports/certificatesofresidency"
            | "GET /api/reports/dependents"
            | "GET /api/reports/employeeworkperiods"
            | "GET /api/reports/taxbooks" => Self::Read,
            _ => match key.split_once(" /api/doc/") {
                Some(("POST", code)) if versioned(code) => Self::Draft(code),
                Some(("GET", path)) => path
                    .strip_suffix("/{id}")
                    .filter(|code| versioned(code))
                    .map_or(Self::Unsupported, Self::Content),
                _ => Self::Unsupported,
            },
        }
    }

    pub fn is_read(self) -> bool {
        matches!(self, Self::Read | Self::Content(_))
    }

    pub fn access(self, eds: &Eds) -> (&'static str, bool) {
        match self {
            Self::Read | Self::Content(_) => ("read", true),
            Self::Unsupported => ("unsupported", false),
            _ => ("action", self.action_enabled(eds)),
        }
    }

    pub fn action_enabled(self, eds: &Eds) -> bool {
        match self {
            Self::Validate => eds.settings.validation_enabled,
            Self::Delete => eds.settings.deletion_enabled,
            Self::Draft(_) => eds.settings.drafts_enabled,
            Self::Read | Self::Content(_) | Self::Unsupported => false,
        }
    }
}

const UNRESOLVED_WARNING: &str = "Swagger omits definitions for required fields. Review unresolved_required before confirming. VID may reject this draft.";

pub(super) fn versioned(code: &str) -> bool {
    static CODE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\A[a-z][a-z0-9]*v[1-9][0-9]*\z").expect("valid VID form pattern")
    });
    CODE.is_match(code)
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

pub fn content_contract(code: &str, op: &Value, catalog: &Catalog) -> bool {
    let model = &op["responses"]["200"]["schema"]["$ref"];
    has_document_id(op) && model_matches(code, model) && catalog.object_model(model)
}

// Only immutable Swagger data belongs in the cache. Permissions are checked per call.
impl Catalog {
    pub fn list_access(&self, eds: &Eds, key: &str, op: &Value) -> (&'static str, bool) {
        let route = Route::parse(key);
        let (kind, allowed) = route.access(eds);
        let enabled = allowed
            && match route {
                Route::Read => true,
                Route::Content(code) => content_contract(code, op, self),
                _ => self.input_schema(key).is_ok(),
            };
        (kind, enabled)
    }

    pub fn input_schema(&self, key: &str) -> Result<&Value, Error> {
        let operation = self.operations.get(key).ok_or(Error::Swagger)?;
        operation
            .input_schema
            .get_or_init(|| self.build_schema(key, &operation.spec))
            .as_ref()
            .ok_or(Error::Swagger)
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
            Route::Content(code) if content_contract(code, op, self) => {}
            Route::Validate if has_document_id(op) && op["responses"]["202"].is_object() => {}
            Route::Delete if has_document_id(op) && op["responses"]["204"].is_object() => {}
            _ => return None,
        }
        super::queries::schema(key, op).ok()
    }

    pub(super) fn check_draft(&self, key: &str, data: &Value) -> Result<&Value, Error> {
        let schema = self.input_schema(key)?;
        if data.as_object().is_none_or(|m| m.is_empty()) {
            return Err(Error::InvalidInput("Expected a nonempty declaration"));
        }
        crate::swagger::validate(schema, data).map_err(Error::Schema)?;
        Ok(schema)
    }
}

pub fn draft_warnings(schema: &Value, result: &mut Value) {
    if let Some(fields) = schema.get("x-unresolved-required") {
        result["warning"] = Value::from(UNRESOLVED_WARNING);
        result["unresolved_required"] = fields.clone();
    }
}
