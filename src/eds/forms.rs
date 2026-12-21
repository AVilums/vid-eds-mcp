mod contracts;
use crate::{
    eds::{Eds, Error, operation::DraftRoute},
    swagger::Catalog,
};
use serde_json::{Value, json};

// Reviewed route segments. Discovery alone must never expand write access.
pub(super) const FORMS: &[&str] = &[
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
}

// Reviewed VID period fields. Never infer a route from a version prefix.
pub(super) fn excise(code: &str) -> bool {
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
    pub fn draft_schema(&self, draft: DraftRoute<'_>, catalog: &Catalog) -> Result<&Value, Error> {
        self.draft_schemas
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
        let code = draft.code;
        let schema = self.draft_schema(draft, self.catalog()?.as_ref())?;
        if data.as_object().is_none_or(|m| m.is_empty()) {
            return Err(Error::InvalidInput("Expected a nonempty declaration"));
        }
        crate::swagger::validate(schema, data).map_err(Error::Schema)?;
        contracts::check_order(code, data)?;
        Ok(schema["x-unresolved-required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect())
    }
}
