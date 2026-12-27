//! Swagger 2 discovery. The application owns the origin and execution policy.
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::OnceLock};

pub mod read;
mod schema;

pub struct Operation {
    pub spec: Value,
    pub input_schema: OnceLock<Option<Value>>,
}

pub struct Catalog {
    pub operations: BTreeMap<String, Operation>,
    definitions: Value,
}

impl Catalog {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let mut spec: Value = serde_json::from_slice(bytes).ok()?;
        if spec["swagger"] != "2.0" || !spec["definitions"].is_object() {
            return None;
        }
        let mut operations = BTreeMap::new();
        for (path, item) in spec["paths"].as_object_mut()? {
            if !path.starts_with('/') {
                return None;
            }
            for (method, op) in item.as_object_mut()? {
                if matches!(
                    method.as_str(),
                    "get" | "post" | "delete" | "put" | "patch" | "head" | "options"
                ) {
                    if !op.is_object() {
                        return None;
                    }
                    let key = format!("{} {path}", method.to_ascii_uppercase());
                    operations.insert(
                        key,
                        Operation {
                            spec: op.take(),
                            input_schema: OnceLock::new(),
                        },
                    );
                }
            }
        }
        if operations.is_empty() {
            return None;
        }
        Some(Self {
            operations,
            definitions: spec["definitions"].take(),
        })
    }

    pub fn object_model(&self, reference: &Value) -> bool {
        reference
            .as_str()
            .and_then(|r| r.strip_prefix("#/definitions/"))
            .is_some_and(|name| self.definitions[name]["type"] == "object")
    }

    /// Build a self-contained request schema using local references only.
    pub fn body_schema(&self, op: &Value, exclude: impl Fn(&str) -> bool) -> Option<Value> {
        let [param] = op["parameters"].as_array()?.as_slice() else {
            return None;
        };
        if param["in"] != "body" || param["required"] != true {
            return None;
        }
        let root = param["schema"]["$ref"].as_str()?;
        let mut unresolved = Vec::new();
        let mut pending = vec![root.to_string()];
        let mut defs = serde_json::Map::new();
        while let Some(reference) = pending.pop() {
            let name = reference.strip_prefix("#/definitions/")?;
            if name.contains(['/', '~']) {
                return None;
            }
            if defs.contains_key(name) {
                continue;
            }
            let original = self.definitions.get(name)?;
            if original["type"] != "object"
                || !original.as_object()?.keys().all(|k| {
                    matches!(
                        k.as_str(),
                        "properties" | "type" | "title" | "required" | "description"
                    )
                })
            {
                return None;
            }
            let mut def = original.clone();
            let fields = def["properties"].as_object_mut()?;
            fields.retain(|key, v| v["readOnly"] != true && (reference != root || !exclude(key)));
            for field in fields.values_mut() {
                check_field(field, &mut pending)?;
            }
            if let Some(required) = original.get("required") {
                let mut writable = Vec::new();
                for key in required.as_array()? {
                    let field = key.as_str()?;
                    if fields.contains_key(field) {
                        writable.push(key.clone());
                    } else if original["properties"].get(field).is_none() {
                        unresolved.push(format!("{name}.{field}"));
                    }
                }
                def["required"] = Value::Array(writable);
            }
            def["additionalProperties"] = json!(false);
            defs.insert(name.to_string(), def);
        }
        let mut schema = json!({"$ref":root});
        schema["definitions"] = Value::Object(defs);
        if !unresolved.is_empty() {
            schema["x-unresolved-required"] = Value::from(unresolved)
        }
        Some(schema)
    }
}

fn check_field(field: &mut Value, pending: &mut Vec<String>) -> Option<()> {
    check_constraints(field)?;
    if field["type"] == "integer" {
        // VID annotates some integers with string lengths.
        let attributes = field.as_object_mut()?;
        attributes.remove("minLength");
        attributes.remove("maxLength");
    }
    let item = if field["type"] == "array" {
        check_constraints(&field["items"])?;
        &field["items"]
    } else {
        field
    };
    if let Some(reference) = item["$ref"].as_str() {
        pending.push(reference.to_owned());
    } else if !matches!(
        item["type"].as_str()?,
        "string" | "integer" | "number" | "boolean"
    ) {
        return None;
    }
    Some(())
}

// Refuse new constraints until their execution semantics are implemented.
fn check_constraints(field: &Value) -> Option<()> {
    for (key, value) in field.as_object()? {
        let valid = match key.as_str() {
            "description" | "example" => true,
            "type" | "$ref" | "pattern" => value.is_string(),
            "format" => matches!(value.as_str()?, "int32" | "int64" | "double" | "byte"),
            "items" => value.is_object(),
            "readOnly" => value.is_boolean(),
            "enum" => value.is_array(),
            "minLength" | "maxLength" => value.is_u64(),
            "minimum" | "maximum" => value.is_number(),
            _ => false,
        };
        if !valid {
            return None;
        }
    }
    Some(())
}

pub use schema::validate;
#[cfg(test)]
#[path = "../../tests/unit/swagger.rs"]
mod tests;
