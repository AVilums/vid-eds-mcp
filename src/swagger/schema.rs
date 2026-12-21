use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::collections::HashMap;

/// Return a schema-owned path, never caller-supplied values or unknown field names.
pub fn validate(root: &Value, input: &Value) -> Result<(), String> {
    let mut validator = Validator {
        root,
        patterns: HashMap::new(),
    };
    validator.check(root, input, "", 0)
}

struct Validator<'a> {
    root: &'a Value,
    patterns: HashMap<String, regex::Regex>,
}
impl Validator<'_> {
    fn check(
        &mut self,
        rule: &Value,
        value: &Value,
        path: &str,
        depth: usize,
    ) -> Result<(), String> {
        let error = |msg: &str| {
            format!(
                "Invalid input at {}: {msg}",
                if path.is_empty() { "/" } else { path }
            )
        };
        if depth > 64 {
            return Err(error("schema nesting limit"));
        }
        if let Some(r) = rule["$ref"].as_str() {
            let target = r
                .strip_prefix("#/definitions/")
                .and_then(|k| self.root["definitions"].get(k))
                .ok_or_else(|| error("unsupported reference"))?;
            return self.check(target, value, path, depth + 1);
        }
        if rule["enum"]
            .as_array()
            .is_some_and(|allowed| !allowed.contains(value))
        {
            return Err(error("unexpected enum value"));
        }
        match rule["type"].as_str() {
            Some("object") => {
                let map = value.as_object().ok_or_else(|| error("expected object"))?;
                let props = rule["properties"]
                    .as_object()
                    .ok_or_else(|| error("missing properties"))?;
                if let Some(required) = rule["required"].as_array() {
                    for key in required.iter().filter_map(Value::as_str) {
                        if !map.contains_key(key)
                            || map[key].as_str().is_some_and(|s| s.trim().is_empty())
                        {
                            return Err(error(&format!("missing {key}")));
                        }
                    }
                }
                // Only locally generated required groups and exclusions.
                // Remote oneOf constructs are rejected by the resolver.
                if let Some(choices) = rule["oneOf"].as_array() {
                    let mut matches = 0;
                    let mut labels = Vec::new();
                    for choice in choices {
                        let keys: Vec<_> = choice["required"]
                            .as_array()
                            .ok_or_else(|| error("invalid alternative"))?
                            .iter()
                            .filter_map(Value::as_str)
                            .collect();
                        let excluded = choice["properties"].as_object().is_some_and(|fields| {
                            fields
                                .iter()
                                .any(|(key, v)| v == false && map.contains_key(key))
                        });
                        if !excluded && keys.iter().all(|k| map.contains_key(*k)) {
                            matches += 1
                        }
                        labels.push(keys.join(" + "));
                    }
                    if matches != 1 {
                        return Err(error(&format!(
                            "provide exactly one of {}",
                            labels.join(", ")
                        )));
                    }
                }
                for (key, v) in map {
                    let field = props
                        .get(key)
                        .ok_or_else(|| error("unknown or non-writable field"))?;
                    self.check(field, v, &format!("{path}/{key}"), depth + 1)?;
                }
            }
            Some("array") => {
                for (i, v) in value
                    .as_array()
                    .ok_or_else(|| error("expected array"))?
                    .iter()
                    .enumerate()
                {
                    self.check(&rule["items"], v, &format!("{path}/{i}"), depth + 1)?;
                }
            }
            Some("string") => {
                let s = value.as_str().ok_or_else(|| error("expected string"))?;
                if rule["format"] == "local-date-time"
                    && (s.len() != 19
                        || !s.get(..10).is_some_and(calendar_date)
                        || !chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S")
                            .is_ok_and(|v| v.format("%Y-%m-%dT%H:%M:%S").to_string() == s))
                {
                    return Err(error("expected a valid YYYY-MM-DDTHH:MM:SS"));
                }
                if rule["format"] == "calendar-date" && !calendar_date(s) {
                    return Err(error("expected a valid YYYY-MM-DD or YYYY-MM-DDT00:00:00"));
                }
                if rule["format"] == "date" && (s.len() != 10 || !calendar_date(s)) {
                    return Err(error("expected YYYY-MM-DD"));
                }
                let len = s.chars().count() as u64;
                if len < rule["minLength"].as_u64().unwrap_or(0)
                    || len > rule["maxLength"].as_u64().unwrap_or(u64::MAX)
                {
                    return Err(error("invalid string length"));
                }
                if let Some(pattern) = rule["pattern"].as_str() {
                    if !self.patterns.contains_key(pattern) {
                        let re =
                            regex::Regex::new(pattern).map_err(|_| error("unsupported pattern"))?;
                        self.patterns.insert(pattern.to_owned(), re);
                    }
                    if !self.patterns[pattern].is_match(s) {
                        return Err(error("pattern mismatch"));
                    }
                }
                if rule["format"] == "byte" && STANDARD.decode(s).is_err() {
                    return Err(error("expected base64"));
                }
            }
            Some("integer" | "number") => {
                if rule["type"] == "integer" {
                    let i = value.as_i64().ok_or_else(|| error("expected integer"))?;
                    if rule["format"] == "int32" && i32::try_from(i).is_err() {
                        return Err(error("expected int32"));
                    }
                }
                let n = value
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| error("expected finite number"))?;
                if rule["minimum"].as_f64().is_some_and(|m| n < m)
                    || rule["maximum"].as_f64().is_some_and(|m| n > m)
                {
                    return Err(error("out of range"));
                }
            }
            Some("boolean") if value.is_boolean() => {}
            _ => return Err(error("unexpected type")),
        }
        Ok(())
    }
}

pub(crate) fn calendar_date(value: &str) -> bool {
    let date = value.strip_suffix("T00:00:00").unwrap_or(value);
    date.len() == 10
        && !date.starts_with("0000")
        && date
            .parse::<chrono::NaiveDate>()
            .is_ok_and(|d| d.to_string() == date)
}
