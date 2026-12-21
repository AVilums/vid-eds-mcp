//! Convert Swagger 2 path/query parameters into a closed input object.
use super::{Catalog, check_constraints};
use serde_json::{Value, json};

pub fn parameters(key: &str, op: &Value) -> Option<Value> {
    let mut props = serde_json::Map::new();
    let mut required = Vec::new();
    if let Some(params) = op.get("parameters") {
        for param in params.as_array()? {
            let mut field = param.clone();
            let map = field.as_object_mut()?;
            let name = map.remove("name")?.as_str()?.to_owned();
            let location = map.remove("in")?;
            let path = key.contains(&format!("{{{name}}}"));
            if location != if path { "path" } else { "query" }
                || path && param["required"] != true
                || !matches!(param["type"].as_str()?, "integer" | "string" | "boolean")
            {
                return None;
            }
            if map.remove("required")?.as_bool()? {
                required.push(name.clone())
            }
            check_constraints(&field)?;
            if props.insert(name, field).is_some() {
                return None;
            }
        }
    }
    Some(
        json!({"type":"object","properties":props,"required":required,"additionalProperties":false}),
    )
}

// serde_urlencoded cannot serialize arbitrary-precision JSON numbers directly.
pub fn query(input: &Value) -> Option<Vec<(&str, String)>> {
    input
        .as_object()?
        .iter()
        .map(|(key, value)| {
            let text = match value {
                Value::String(s) => s.clone(),
                Value::Number(_) | Value::Bool(_) => value.to_string(),
                _ => return None,
            };
            Some((key.as_str(), text))
        })
        .collect()
}

impl Catalog {
    /// Keep only reviewed properties of documented models, including nested rows.
    pub fn filter_response(
        &self,
        rule: &Value,
        value: &mut Value,
        policy: fn(&str) -> Option<(&str, &str)>,
    ) -> Option<()> {
        if let Some(reference) = rule.get("$ref") {
            let name = reference.as_str()?.strip_prefix("#/definitions/")?;
            let fields = self.definitions.get(name)?.get("properties")?.as_object()?;
            let (required, optional) = policy(name)?;
            let map = value.as_object_mut()?;
            map.retain(|key, _| {
                fields.contains_key(key)
                    && required
                        .split_ascii_whitespace()
                        .chain(optional.split_ascii_whitespace())
                        .any(|k| k == key)
            });
            if required
                .split_ascii_whitespace()
                .any(|k| map.get(k).is_none_or(Value::is_null))
            {
                return None;
            }
            for (k, v) in map {
                if !v.is_null() {
                    self.filter_response(&fields[k], v, policy)?;
                }
            }
        } else {
            match rule["type"].as_str()? {
                "array" => {
                    for item in value.as_array_mut()? {
                        self.filter_response(&rule["items"], item, policy)?;
                    }
                }
                "string" if value.is_string() => {}
                "integer" if value.is_i64() => {}
                "number" if value.is_number() => {}
                "boolean" if value.is_boolean() => {}
                _ => return None,
            }
        }
        Some(())
    }
}
