use super::{Eds, Error, Route, operation::DraftRoute};
use crate::swagger::Catalog;
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

pub const WARNING: &str = "Swagger omits definitions for required fields. Review unresolved_required before confirming. VID may reject this draft.";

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

pub fn content_contract(code: &str, op: &Value, catalog: &Catalog) -> bool {
    let model = &op["responses"]["200"]["schema"]["$ref"];
    let Some([id]) = op["parameters"].as_array().map(Vec::as_slice) else {
        return false;
    };
    id["name"] == "id"
        && id["in"] == "path"
        && id["required"] == true
        && id["type"] == "integer"
        && model_matches(code, model)
        && catalog.object_model(model)
}

#[cfg(test)]
pub fn draft_schema(catalog: &Catalog, key: &str) -> Result<Value, Error> {
    let super::Route::Draft(draft) = super::Route::parse(key) else {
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
