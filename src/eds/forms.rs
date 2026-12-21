mod contracts;
use crate::{
    eds::{Eds, Error},
    swagger::Catalog,
};
use serde_json::{Value, json};
pub const VALIDATE: &str = "GET /api/doc/{id}/validate";

// Reviewed route segments. Discovery alone must never expand write access.
const FORMS: &[&str] = &[
    "aamv1",
    "anav6",
    "andv3",
    "andv5",
    "anecv3",
    "anecv4",
    "aniav3",
    "ankbv2",
    "ankbv3",
    "ankbv4",
    "annv3",
    "annv4",
    "annv5",
    "annv6",
    "antv2",
    "antv3",
    "antv4",
    "apdrgpv3",
    "apdrgpv4",
    "apdrkgpv3",
    "apdrkgpv4",
    "asprv1",
    "bgpv4",
    "bkgpv4",
    "bnagpv3",
    "bnagpv4",
    "dac7v1",
    "ddzv3",
    "ddzv4",
    "ddzv5",
    "dk1v3",
    "dkv4",
    "dkv5",
    "dkv6",
    "drnv4",
    "dzav2",
    "fsndv1",
    "gdv3",
    "gdv4",
    "hksv1",
    "idijv2",
    "iikv1",
    "ikgpv2",
    "inrv2",
    "inrv3",
    "kvkiv1",
    "mmkv1",
    "mnv4",
    "mnv5",
    "mnv6",
    "ninav2",
    "ninav3",
    "nltivndv4",
    "pfpiskv3",
    "pfpiskv4",
    "ppinv1",
    "pvn3v3",
    "pvnav2",
    "pvngv2",
    "pvnsv3",
    "pvnv6",
    "pvnv7",
    "rogpv3",
    "smecpv1",
    "tnav2",
    "tnav3",
    "tsrnv1",
    "uienv5",
    "uinniv2",
    "vasv2",
    "zdnv3",
    "zpsv1",
    "zslv1",
];

pub fn draft_code(operation: &str) -> Option<&str> {
    let code = operation.strip_prefix("POST /api/doc/")?;
    FORMS.contains(&code).then_some(code)
}

pub fn content_code(operation: &str) -> Option<&str> {
    let code = operation
        .strip_prefix("GET /api/doc/")?
        .strip_suffix("/{id}")?;
    FORMS.contains(&code).then_some(code)
}

pub fn draft_schema(catalog: &Catalog, operation: &str) -> Result<Value, Error> {
    let code = draft_code(operation).ok_or(Error::InvalidInput("Draft route not approved"))?;
    let op = catalog.operations.get(operation).ok_or(Error::Swagger)?;
    let model = op["parameters"][0]["schema"]["$ref"]
        .as_str()
        .ok_or(Error::Swagger)?;
    if !model
        .to_ascii_lowercase()
        .starts_with(&format!("#/definitions/{code}."))
        || op["responses"]["201"]["schema"]["type"] != "integer"
    {
        return Err(Error::Swagger);
    }
    let mut schema = catalog
        .body_schema(op, |key| {
            matches!(key, "NmrKods" | "Id" | "UID" | "InformacijaPielasita")
                || key.starts_with("Precizej")
                || (code == "mnv6" && matches!(key, "R1" | "R2" | "R2Mais"))
        })
        .ok_or(Error::Swagger)?;
    apply_period_rules(code, &mut schema)?;
    contracts::resolve(code, &mut schema)?;
    // Preserve the narrower original-declaration contract for MNv6.
    if code == "mnv6" {
        let root = &mut schema["definitions"][model.trim_start_matches("#/definitions/")];
        for field in ["Ceturksnis", "R1_1", "R1_2", "R1_3"] {
            if root["properties"].get(field).is_none() {
                return Err(Error::Swagger);
            }
            let required = root["required"].as_array_mut().ok_or(Error::Swagger)?;
            if !required.iter().any(|k| k == field) {
                required.push(json!(field))
            }
        }
        root["properties"]["Gads"]["minimum"] = json!(1000);
        root["properties"]["Gads"]["maximum"] = json!(9999);
        root["properties"]["Epasts"]["pattern"] = json!(r"^[^@\s]+@[^@\s]+$");
    }
    Ok(schema)
}

// Reviewed VID period fields. Never infer a route from a version prefix.
fn excise(code: &str) -> bool {
    matches!(
        code,
        "andv3"
            | "andv5"
            | "anav6"
            | "anecv3"
            | "anecv4"
            | "ankbv2"
            | "ankbv3"
            | "ankbv4"
            | "annv3"
            | "annv4"
            | "annv5"
            | "annv6"
            | "antv2"
            | "antv3"
            | "antv4"
    )
}

// VID marks internal period names as required without declaring them on the
// wire. Only resolve known root-level names for reviewed versions. Never
// synthesize dates or remove unresolved requirements from nested rows.
fn apply_period_rules(code: &str, schema: &mut Value) -> Result<(), Error> {
    let aliases: &[&str] = match code {
        "ddzv3" | "ddzv4" | "ddzv5" | "inrv2" | "inrv3" | "zslv1" => &["TaksMenesis"],
        "pvnv6" | "pvnv7" | "pfpiskv3" | "pfpiskv4" => &["TaksPeriodsNo", "TaksPeriodsLidz"],
        _ if excise(code) => &["TaxationDateTo"],
        _ => return Ok(()),
    };
    let model = schema["$ref"]
        .as_str()
        .and_then(|r| r.strip_prefix("#/definitions/"))
        .ok_or(Error::Swagger)?
        .to_owned();
    let expected: Vec<_> = aliases
        .iter()
        .map(|name| json!(format!("{model}.{name}")))
        .collect();
    let Some(missing) = schema["x-unresolved-required"].as_array() else {
        return Ok(());
    };
    if !expected.iter().all(|field| missing.contains(field)) {
        return Ok(());
    }
    let root = &mut schema["definitions"][&model];
    let resolved = if excise(code) {
        excise_period(code, root)?
    } else {
        report_period(code, root)?
    };
    if !resolved {
        return Ok(());
    }
    let unresolved = schema["x-unresolved-required"]
        .as_array_mut()
        .ok_or(Error::Swagger)?;
    unresolved.retain(|field| !expected.contains(field));
    if unresolved.is_empty() {
        schema
            .as_object_mut()
            .ok_or(Error::Swagger)?
            .remove("x-unresolved-required");
    }
    Ok(())
}

// Natural gas is monthly. The other reviewed excise forms use either
// the reporting month or the transaction date depending on taxpayer status.
fn excise_period(code: &str, root: &mut Value) -> Result<bool, Error> {
    let dated = !matches!(code, "andv3" | "andv5");
    let props = &root["properties"];
    let required = root["required"].as_array().ok_or(Error::Swagger)?;
    let has = |name: &str| required.iter().any(|k| k == name);
    if !has("Gads")
        || !has("Menesis")
        || has("Datums") != dated
        || props["Gads"]["type"] != "integer"
        || props["Gads"].get("minimum").is_some()
        || props["Gads"].get("maximum").is_some()
        || props["Menesis"]["type"] != "integer"
        || props["Menesis"]["minimum"] != 0
        || props["Menesis"]["maximum"] != 12
        || props.get("Datums").is_some() != dated
        || dated
            && (props["Datums"]["type"] != "string"
                || props["Datums"].get("format").is_some()
                || props["Datums"].get("pattern").is_some())
    {
        return Ok(false);
    }
    root["properties"]["Gads"]["minimum"] = json!(1000);
    root["properties"]["Gads"]["maximum"] = json!(9999);
    root["properties"]["Menesis"]["minimum"] = json!(1);
    if dated {
        root["required"]
            .as_array_mut()
            .ok_or(Error::Swagger)?
            .retain(|k| !matches!(k.as_str(), Some("Gads" | "Menesis" | "Datums")));
        root["properties"]["Datums"]["format"] = json!("calendar-date");
        root["properties"]["Datums"]["pattern"] =
            json!(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}(T00:00:00)?$");
        root["oneOf"] = json!([
            {"required":["Gads","Menesis"],"properties":{"Datums":false}},
            {"required":["Datums"],"properties":{"Gads":false,"Menesis":false}}
        ]);
    }
    Ok(true)
}

fn report_period(code: &str, root: &mut Value) -> Result<bool, Error> {
    if !root["required"]
        .as_array()
        .is_some_and(|fields| fields.iter().any(|k| k == "ParskGads"))
    {
        return Ok(false);
    }
    let props = &mut root["properties"];
    if props["ParskGads"]["type"] != "integer"
        || props["ParskGads"].get("minimum").is_some()
        || props["ParskGads"].get("maximum").is_some()
    {
        return Ok(false);
    }
    if matches!(code, "pvnv6" | "pvnv7" | "pfpiskv3" | "pfpiskv4") {
        let month = &props["ParskMen"];
        let quarter = &props["ParskCeturksnis"];
        if month["type"] != "integer"
            || month["minimum"] != 0
            || month["maximum"] != 12
            || quarter["type"] != "integer"
            || quarter["minimum"] != 1
            || quarter["maximum"] != 4
            || root["required"]
                .as_array()
                .is_none_or(|r| r.iter().any(|k| k == "TaksPusgads"))
        {
            return Ok(false);
        }
        root["properties"]
            .as_object_mut()
            .ok_or(Error::Swagger)?
            .remove("TaksPusgads");
        if matches!(code, "pfpiskv3" | "pfpiskv4") {
            if !root["required"]
                .as_array()
                .is_some_and(|r| r.iter().any(|k| k == "IesniegsanasVeids"))
            {
                return Ok(false);
            }
            let kind = &mut root["properties"]["IesniegsanasVeids"];
            if kind["type"] != "integer" || kind.get("enum").is_some() {
                return Ok(false);
            }
            kind["enum"] = json!([1]);
            root["properties"]["ParskMen"]["description"] =
                json!("0 for an annual report, 1–12 for a month.");
        } else {
            root["properties"]["ParskMen"]["minimum"] = json!(1);
        }
        root["oneOf"] = json!([{"required":["ParskMen"]},{"required":["ParskCeturksnis"]}]);
    } else {
        if props["ParskMen"]["type"] != "string" || props["ParskMen"].get("pattern").is_some() {
            return Ok(false);
        }
        props["ParskMen"]["pattern"] = json!("^(0[1-9]|1[0-2])$");
        let required = root["required"].as_array_mut().ok_or(Error::Swagger)?;
        if !required.iter().any(|k| k == "ParskMen") {
            required.push(json!("ParskMen"))
        }
    }
    root["properties"]["ParskGads"]["minimum"] = json!(1000);
    root["properties"]["ParskGads"]["maximum"] = json!(9999);
    Ok(true)
}

impl Eds {
    pub fn actions_enabled(&self) -> bool {
        self.validation_enabled() || self.drafts_enabled()
    }

    pub fn action_enabled(&self, op: &str) -> bool {
        if op == VALIDATE {
            self.validation_enabled()
        } else {
            draft_code(op).is_some() && self.drafts_enabled()
        }
    }

    fn check_action(&self, op: &str, data: &Value) -> Result<Vec<String>, Error> {
        if op == VALIDATE {
            validation_id(data)?;
            return Ok(Vec::new());
        }
        let code = draft_code(op).ok_or(Error::InvalidInput("Unsupported action"))?;
        let schema = draft_schema(self.catalog()?.as_ref(), op)?;
        if data.as_object().is_none_or(|m| m.is_empty()) {
            return Err(Error::InvalidInput("Expected a nonempty declaration"));
        }
        crate::swagger::validate(&schema, data).map_err(Error::Schema)?;
        contracts::check_order(code, data)?;
        Ok(schema["x-unresolved-required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect())
    }

    pub fn preview_action(&self, operation: &str, data: &Value) -> Result<Value, Error> {
        let unresolved = self.check_action(operation, data)?;
        let enabled = unresolved.is_empty() && self.action_enabled(operation);
        let id = enabled
            .then(|| self.previews.issue(&binding(operation, data)))
            .transpose()?;
        let mut summary = json!({});
        for key in [
            "id",
            "Gads",
            "TaksGads",
            "ParskGads",
            "Ceturksnis",
            "Menesis",
            "TaksMenesis",
            "ParskMen",
            "ParskCeturksnis",
        ] {
            if data[key].is_i64() {
                summary[key] = data[key].clone()
            }
        }
        if draft_code(operation).is_some_and(excise)
            && data["Datums"]
                .as_str()
                .is_some_and(crate::swagger::calendar_date)
        {
            summary["Datums"] = data["Datums"].clone();
        }
        if data["ParskMen"]
            .as_str()
            .is_some_and(|s| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()))
        {
            summary["ParskMen"] = data["ParskMen"].clone();
        }
        Ok(
            json!({"operation":operation,"enabled":enabled,"preview_id":id,"summary":summary,
            "unresolved_required":unresolved,"field_count":data.as_object().map(|m|m.len()),"expires_in_seconds":600}),
        )
    }

    pub fn execute_action(
        &self,
        operation: &str,
        data: &Value,
        id: &str,
        confirm: bool,
    ) -> Result<Value, Error> {
        if !confirm {
            return Err(Error::InvalidInput(
                "Confirm the reviewed action before proceeding",
            ));
        }
        if !self.action_enabled(operation) {
            return Err(Error::InvalidInput("Action disabled or unsupported"));
        }
        if !self.check_action(operation, data)?.is_empty() {
            return Err(Error::InvalidInput(
                "Missing required field definitions in VID Swagger. Creation blocked",
            ));
        }
        self.previews.consume(id, &binding(operation, data))?;
        if operation == VALIDATE {
            return serde_json::to_value(self.validate_document(validation_id(data)?)?)
                .map_err(|_| Error::InvalidResponse);
        }
        let code = draft_code(operation).ok_or(Error::InvalidInput("Unsupported draft"))?;
        self.create_draft(code, &data.to_string())
            .map(|draft| json!({"operation":operation,"id":draft.id}))
    }
}

fn binding(operation: &str, data: &Value) -> String {
    format!("{operation}\n{data}")
}

fn validation_id(data: &Value) -> Result<i32, Error> {
    data["id"]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .filter(|n| *n > 0 && data.as_object().is_some_and(|m| m.len() == 1))
        .ok_or(Error::InvalidInput("Expected only a positive document id"))
}
