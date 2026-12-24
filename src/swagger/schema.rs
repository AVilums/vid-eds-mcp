use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::{cmp::Ordering, collections::HashMap};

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
    patterns: HashMap<&'a str, Result<regex::Regex, regex::Error>>,
}
impl<'a> Validator<'a> {
    fn check(
        &mut self,
        rule: &'a Value,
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
                for (key, v) in map {
                    let field = props
                        .get(key)
                        .ok_or_else(|| error("unknown or non-writable field"))?;
                    self.check(field, v, &format!("{path}/{key}"), depth + 1)?;
                }
            }
            Some("array") => {
                let items = value.as_array().ok_or_else(|| error("expected array"))?;
                for (i, v) in items.iter().enumerate() {
                    self.check(&rule["items"], v, &format!("{path}/{i}"), depth + 1)?;
                }
            }
            Some("string") => {
                let s = value.as_str().ok_or_else(|| error("expected string"))?;
                if rule["format"] == "date" && !calendar_date(s) {
                    return Err(error("expected YYYY-MM-DD"));
                }
                let len = s.chars().count() as u64;
                if len < rule["minLength"].as_u64().unwrap_or(0)
                    || len > rule["maxLength"].as_u64().unwrap_or(u64::MAX)
                {
                    return Err(error("invalid string length"));
                }
                if let Some(pattern) = rule["pattern"].as_str() {
                    let regex = self
                        .patterns
                        .entry(pattern)
                        .or_insert_with(|| regex::Regex::new(pattern))
                        .as_ref()
                        .map_err(|_| error("unsupported pattern"))?;
                    if !regex.is_match(s) {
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
                if value.as_f64().is_none_or(|n| !n.is_finite()) {
                    return Err(error("expected finite number"));
                }
                for (key, outside) in [("minimum", Ordering::Less), ("maximum", Ordering::Greater)]
                {
                    if let Some(bound) = rule.get(key) {
                        let order = compare_numbers(value, bound)
                            .ok_or_else(|| error("unsupported numeric range"))?;
                        if order == outside {
                            return Err(error("out of range"));
                        }
                    }
                }
            }
            Some("boolean") if value.is_boolean() => {}
            _ => return Err(error("unexpected type")),
        }
        Ok(())
    }
}

fn compare_numbers(left: &Value, right: &Value) -> Option<Ordering> {
    if let (Some(a), Some(b)) = (left.as_i64(), right.as_i64()) {
        return Some(a.cmp(&b));
    }
    let (a_sign, a_pos, a_digits) = decimal_parts(left.as_number()?.as_str())?;
    let (b_sign, b_pos, b_digits) = decimal_parts(right.as_number()?.as_str())?;
    let magnitude = a_pos.cmp(&b_pos).then_with(|| a_digits.cmp(b_digits));
    Some(a_sign.cmp(&b_sign).then(if a_sign < 0 {
        magnitude.reverse()
    } else {
        magnitude
    }))
}

// Compare decimal position, then significant digits, without expanding exponents.
// For example, 0.01230 and 123e-4 both give position -1 and digits 123.
fn decimal_parts(raw: &str) -> Option<(i8, i64, impl Iterator<Item = u8> + '_)> {
    let unsigned = raw.trim_start_matches('-');
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
    let fraction_len = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let significant = mantissa.trim_start_matches(['0', '.']);
    let sign = if significant.is_empty() {
        0
    } else if raw.starts_with('-') {
        -1
    } else {
        1
    };
    let count = significant.bytes().filter(u8::is_ascii_digit).count();
    let position = if sign == 0 {
        0
    } else {
        exponent
            .parse::<i64>()
            .ok()?
            .checked_add(count as i64 - fraction_len as i64)?
    };
    let digits = significant
        .trim_end_matches(['0', '.'])
        .bytes()
        .filter(u8::is_ascii_digit);
    Some((sign, position, digits))
}

fn calendar_date(date: &str) -> bool {
    date.len() == 10
        && !date.starts_with("0000")
        && date
            .parse::<chrono::NaiveDate>()
            .is_ok_and(|d| d.to_string() == date)
}
