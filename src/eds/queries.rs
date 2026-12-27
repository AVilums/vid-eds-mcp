//! Prepare, execute and page approved reads using native VID parameters.
use super::{
    Eds, Error, Route,
    client::{DEFAULT_JSON_LIMIT, DOCUMENT_STATES, DOCUMENT_STATES_LIMIT},
    fields::for_model,
    routes::{self, PAYMENTS, POSITIONS, TAXI},
};
use crate::swagger;
use serde::Deserialize;
use serde_json::{Value, json};

const LIMIT: &str = "atgrieztIerakstus";
const OFFSET: &str = "izlaistIerakstus";
const RANGES: [(&str, &str); 5] = [
    ("periodsNo", "periodsLidz"),
    ("iesniegtsNo", "iesniegtsLidz"),
    ("izveidotsNo", "izveidotsLidz"),
    ("datumsNoIntervalsNo", "datumsNoIntervalsLidz"),
    ("datumsLidzIntervalsNo", "datumsLidzIntervalsLidz"),
];

impl Eds {
    pub fn read(&self, key: &str, mut input: Value) -> Result<Value, Error> {
        let kind = Route::parse(key);
        if !kind.is_read() {
            return Err(Error::InvalidInput("Not an approved read operation"));
        }
        let route = key.strip_prefix("GET /api/").ok_or(Error::Swagger)?;
        let catalog = self.catalog()?;
        let op = catalog.operations.get(key).ok_or(Error::Swagger)?;
        prepare(key, catalog.schema_for(key, op)?, &mut input)?;
        if let Route::Content(code) = kind {
            // The cached schema already verifies the form model and positive path ID.
            let id = document_id(&input)?;
            return self.authenticated(&format!("doc/{code}/{id}"))?.content();
        }

        let id = (key == routes::DETAILS)
            .then(|| document_id(&input))
            .transpose()?;
        let (mut request, limit) = match id {
            Some(id) => {
                input.as_object_mut().ok_or(Error::Swagger)?.remove("id");
                (self.document_request(id)?, DEFAULT_JSON_LIMIT)
            }
            None if route == DOCUMENT_STATES => (self.authenticated(route)?, DOCUMENT_STATES_LIMIT),
            None => (self.authenticated(route)?, DEFAULT_JSON_LIMIT),
        };
        if key != POSITIONS && input.as_object().is_some_and(|q| !q.is_empty()) {
            request = request.query(&swagger::read::query(&input).ok_or(Error::Swagger)?)?
        }
        let mut data: Value = request.json(limit)?;
        catalog
            .filter_response(&op.spec["responses"]["200"]["schema"], &mut data, for_model)
            .ok_or(Error::InvalidResponse)?;
        if let Some(id) = id {
            if data["Id"] != id {
                return Err(Error::InvalidResponse);
            }
            if data["DokumentaVersija"]
                .as_str()
                .is_none_or(|s| s.trim().is_empty())
                && let Ok(version) = self.listed_document_version(id)
            {
                data["DokumentaVersija"] = json!(version)
            }
        }
        page(key, &input, data)
    }
}

pub(super) fn schema(key: &str, op: &Value) -> Result<Value, Error> {
    let mut schema = swagger::read::parameters(key, op).ok_or(Error::Swagger)?;
    let props = &mut schema["properties"];
    if key == POSITIONS {
        // VID returns the full dictionary. Search and page locally.
        props["query"] =
            json!({"type":"string","description":"Substring of position code or title"});
        for name in [LIMIT, OFFSET] {
            props[name] = json!({"type":"integer","format":"int32"})
        }
    }
    if matches!(
        key,
        POSITIONS | PAYMENTS | TAXI | "GET /api/doc" | "GET /api/officials"
    ) {
        for (name, min, default) in [
            (OFFSET, 0, 0),
            (LIMIT, 1, if key == POSITIONS { 25 } else { 10 }),
        ] {
            if props[name]["type"] != "integer" {
                return Err(Error::Swagger);
            }
            props[name]["minimum"] = json!(min);
            props[name]["default"] = json!(default);
        }
        props[LIMIT]["maximum"] = json!(100);
    }
    if key == "GET /api/officials" {
        if props["aktuals"]["type"] != "boolean" {
            return Err(Error::Swagger);
        }
        props["aktuals"]["default"] = json!(true);
    }
    if key.ends_with("/{id}") && props["id"]["type"] != "integer" {
        return Err(Error::Swagger);
    }
    for (name, rule) in props.as_object_mut().ok_or(Error::Swagger)? {
        match name.as_str() {
            "dokumentaVeidsKods"
            | "personasKods"
            | "saistibasDokumentaNr"
            | "maksajumaUzdevumaNr"
            | "iesniedzejs"
            | "parvadatajaRegNr"
            | "autovaditajaPersonasKods"
            | "transportlidzeklaNr" => rule["pattern"] = json!(r"\S"),
            "id" => rule["minimum"] = json!(1),
            "pmnmIzmainas" => {
                rule["minimum"] = json!(0);
                rule["maximum"] = json!(2);
            }
            "datums" | "stavoklisUz" => rule["format"] = json!("date"),
            k if RANGES.iter().any(|(a, b)| k == *a || k == *b) => rule["format"] = json!("date"),
            _ => {}
        }
    }
    schema["required"]
        .as_array_mut()
        .ok_or(Error::Swagger)?
        .retain(|k| k != LIMIT && k != OFFSET && k != "aktuals");
    Ok(schema)
}

fn prepare(key: &str, schema: &Value, input: &mut Value) -> Result<(), Error> {
    let map = input
        .as_object_mut()
        .ok_or(Error::InvalidInput("Expected a query object"))?;
    for (k, v) in schema["properties"].as_object().ok_or(Error::Swagger)? {
        if let Some(default) = v.get("default")
            && map.get(k).is_none_or(Value::is_null)
        {
            map.insert(k.clone(), default.clone());
        }
    }
    swagger::validate(schema, input).map_err(Error::Schema)?;
    for (from, to) in RANGES {
        if let (Some(a), Some(b)) = (input[from].as_str(), input[to].as_str())
            && a > b
        {
            return Err(Error::Schema(format!("{from} must be on or before {to}")));
        }
    }
    if key == PAYMENTS && input["periodsNo"].as_str().is_none_or(|s| s < "2021-01-01") {
        return Err(Error::InvalidInput(
            "Payment transactions start on 2021-01-01",
        ));
    }
    if let Some(offset) = input[OFFSET].as_i64()
        && offset
            .checked_add(input[LIMIT].as_i64().ok_or(Error::Swagger)?)
            .is_none_or(|n| n > i32::MAX as i64)
    {
        return Err(Error::InvalidInput("Page exceeds the EDS range"));
    }
    Ok(())
}

fn document_id(input: &Value) -> Result<i32, Error> {
    i32::deserialize(&input["id"]).map_err(|_| Error::InvalidInput("Expected positive id"))
}

fn page(key: &str, input: &Value, mut data: Value) -> Result<Value, Error> {
    // MCP structuredContent must be an object even when VID returns an array.
    if data.is_array() {
        data = Value::from_iter([("data", data)]);
    }
    let Some(limit) = input[LIMIT].as_u64() else {
        return Ok(data);
    };
    let offset = input[OFFSET].as_u64().ok_or(Error::Swagger)?;
    let field = match key {
        PAYMENTS => "Transakcijas",
        TAXI => "Parvadajumi",
        _ => "data",
    };
    let rows = data[field].as_array_mut().ok_or(Error::InvalidResponse)?;
    let next = if key == POSITIONS {
        let query = input["query"].as_str().unwrap_or_default().trim();
        if !query.is_empty() {
            let q = query.to_lowercase();
            rows.retain(|r| {
                ["Key", "Value"]
                    .into_iter()
                    .filter_map(|k| r[k].as_str())
                    .any(|s| s.to_lowercase().contains(&q))
            });
        }
        let total = rows.len() as u64;
        rows.drain(..(offset as usize).min(rows.len()));
        rows.truncate(limit as usize);
        data["total"] = json!(total);
        offset + limit < total
    } else {
        if rows.len() > limit as usize {
            return Err(Error::InvalidResponse);
        }
        rows.len() == limit as usize
    };
    data["next_offset"] = json!(next.then_some(offset + limit));
    Ok(data)
}

#[cfg(test)]
#[path = "../../tests/unit/endpoints.rs"]
mod query_tests;
