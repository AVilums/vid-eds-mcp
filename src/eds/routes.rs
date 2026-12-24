use super::{Eds, Error};
use crate::swagger::Catalog;
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

pub(super) const VALIDATE: &str = "GET /api/doc/{id}/validate";
pub(super) const DETAILS: &str = "GET /api/doc/{id}";
pub(super) const SUBMIT: &str = "GET /api/doc/{id}/submit";
pub(super) const DELETE: &str = "DELETE /api/doc/{id}";

pub(super) const POSITIONS: &str = "GET /api/officials/positions";
pub(super) const PAYMENTS: &str = "GET /api/reports/paymenttransactions";
pub(super) const TAXI: &str = "GET /api/reports/taxicarriages";

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DraftRoute<'a> {
    key: &'a str,
    pub(super) code: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Route<'a> {
    Read,
    Content(&'a str),
    Draft(DraftRoute<'a>),
    Validate,
    Submit,
    Delete,
    Unsupported,
}

impl<'a> Route<'a> {
    // VID uses GET for actions too. Discovery alone never grants access.
    pub fn parse(key: &'a str) -> Self {
        match key {
            VALIDATE => Self::Validate,
            SUBMIT => Self::Submit,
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
            _ => {
                if let Some(code) = key.strip_prefix("POST /api/doc/").filter(|c| versioned(c)) {
                    return Self::Draft(DraftRoute { key, code });
                }
                if let Some(code) = key
                    .strip_prefix("GET /api/doc/")
                    .and_then(|path| path.strip_suffix("/{id}"))
                    .filter(|c| versioned(c))
                {
                    return Self::Content(code);
                }
                Self::Unsupported
            }
        }
    }

    pub fn is_read(self) -> bool {
        matches!(self, Self::Read | Self::Content(_))
    }

    pub fn document_action_schema(self, catalog: &Catalog) -> Result<Value, Error> {
        let (key, success) = match self {
            Self::Validate => (VALIDATE, "202"),
            Self::Submit => (SUBMIT, "202"),
            Self::Delete => (DELETE, "204"),
            _ => return Err(Error::Swagger),
        };
        let op = catalog.operations.get(key).ok_or(Error::Swagger)?;
        if !op["responses"][success].is_object() || !has_document_id(op) {
            return Err(Error::Swagger);
        }
        super::queries::schema(key, op)
    }

    pub fn action_enabled(self, eds: &Eds) -> bool {
        match self {
            Self::Validate => eds.settings.validation_enabled,
            Self::Submit => eds.settings.submission_enabled,
            Self::Delete => eds.settings.deletion_enabled,
            Self::Draft(_) => eds.settings.drafts_enabled,
            Self::Read | Self::Content(_) | Self::Unsupported => false,
        }
    }
}

pub const UNRESOLVED_WARNING: &str = "Swagger omits definitions for required fields. Review unresolved_required before confirming. VID may reject this draft.";

type SchemaSlot = OnceLock<Result<Value, Error>>;
pub(super) type DraftSchemas = OnceLock<BTreeMap<String, SchemaSlot>>;

pub(super) fn versioned(code: &str) -> bool {
    let Some((form, revision)) = code.rsplit_once('v') else {
        return false;
    };
    form.starts_with(|c: char| c.is_ascii_lowercase())
        && form
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && !revision.is_empty()
        && !revision.starts_with('0')
        && revision.bytes().all(|b| b.is_ascii_digit())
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

#[cfg(test)]
pub fn draft_schema(catalog: &Catalog, key: &str) -> Result<Value, Error> {
    let Route::Draft(draft) = Route::parse(key) else {
        return Err(Error::InvalidInput("Draft route not approved"));
    };
    draft.resolve(catalog)
}

impl DraftRoute<'_> {
    fn resolve(self, catalog: &Catalog) -> Result<Value, Error> {
        let Self {
            key: operation,
            code,
        } = self;
        let op = catalog.operations.get(operation).ok_or(Error::Swagger)?;
        if !model_matches(code, &op["parameters"][0]["schema"]["$ref"])
            || op["responses"]["201"]["schema"]["type"] != "integer"
        {
            return Err(Error::Swagger);
        }
        catalog
            .body_schema(op, |key| {
                matches!(key, "NmrKods" | "Id" | "UID" | "InformacijaPielasita")
                    || key.starts_with("Precizej")
            })
            .ok_or(Error::Swagger)
    }
}

impl Eds {
    pub fn draft_schema(&self, draft: DraftRoute<'_>, catalog: &Catalog) -> Result<&Value, Error> {
        self.draft_schemas
            .get_or_init(|| {
                catalog
                    .operations
                    .keys()
                    .filter_map(|key| match Route::parse(key) {
                        Route::Draft(d) => Some((d.code.to_owned(), OnceLock::new())),
                        _ => None,
                    })
                    .collect()
            })
            .get(draft.code)
            .ok_or(Error::Swagger)?
            .get_or_init(|| draft.resolve(catalog))
            .as_ref()
            .map_err(Clone::clone)
    }

    pub(super) fn check_draft(
        &self,
        draft: DraftRoute<'_>,
        data: &Value,
    ) -> Result<Vec<String>, Error> {
        let schema = self.draft_schema(draft, self.catalog()?.as_ref())?;
        if data.as_object().is_none_or(|m| m.is_empty()) {
            return Err(Error::InvalidInput("Expected a nonempty declaration"));
        }
        crate::swagger::validate(schema, data).map_err(Error::Schema)?;
        Ok(schema["x-unresolved-required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect())
    }
}
