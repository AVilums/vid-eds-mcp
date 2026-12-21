// VID-specific exceptions for published fields missing from Swagger properties.
// Match the full missing set so a change in a nested definition stays blocked.
use crate::eds::Error;
use serde_json::{Value, json};

const TIMES: [&str; 3] = [
    "IerakstaDatumsArLaiku",
    "DarbaUzsaksanasDatumsArLaiku",
    "DarbaBeigsanasDatumsArLaiku",
];

pub(super) fn resolve(code: &str, schema: &mut Value) -> Result<(), Error> {
    let Some(missing) = schema["x-unresolved-required"].as_array() else {
        return Ok(());
    };
    let (model, expected): (&str, &[&str]) = match code {
        "aniav3" => ("ANIAv3.ANIAv3Model", &["ANIAv3.ANIAv3Model.LikmeId"]),
        "pvnsv3" => (
            "PVNSv3.PVNSv3Model",
            &["PVNSv3.PVNSv3Model.IzslegsanasDatumsTicks"],
        ),
        "pvnav2" => (
            "PVNAv2.PVNAv2Model",
            &[
                "PVNAv2.PVNAv2Model.TaxationDateFrom",
                "PVNAv2.PVNAv2Model.TaxationDateTo",
            ],
        ),
        "pvngv2" => ("PVNGv2.PVNGv2Model", &["PVNGv2.PVN4.R3", "PVNGv2.PVN4.R4"]),
        "uinniv2" => (
            "UINNIv2.UINNIv2Model",
            &["UINNIv2.UINNIv2Model.TaksMenesis", "UINNIv2.R.NodoklaSumma"],
        ),
        "tsrnv1" => (
            "TSRNv1.TSRNv1Model",
            &[
                "TSRNv1.TSRNv1Model.IerakstaDatums",
                "TSRNv1.TSRNv1Model.IerakstaLaiks",
                "TSRNv1.TSRNv1Model.DarbaUzsaksanasDatums",
                "TSRNv1.TSRNv1Model.DarbaUzsaksanasDatumsLaiks",
                "TSRNv1.TSRNv1Model.DarbaBeigsanasDatums",
                "TSRNv1.TSRNv1Model.DarbaBeigsanasDatumsLaiks",
            ],
        ),
        _ => return Ok(()),
    };
    if schema["$ref"] != format!("#/definitions/{model}")
        || missing.len() != expected.len()
        || !expected.iter().all(|key| missing.iter().any(|v| v == key))
    {
        return Ok(());
    }
    let defs = &mut schema["definitions"];
    let root = &mut defs[model];
    match code {
        "aniav3" => {
            if root["properties"]["PrecuGrupas"]["type"] != "string"
                || root["properties"]["NmVeids"]["type"] != "string"
            {
                return Err(Error::Swagger);
            }
            date(root, "LikmesDatums")?;
            for key in ["LikmesDatums", "PrecuGrupas", "NmVeids"] {
                require(root, key)?
            }
            // VID fills these from the rate selection.
            let props = root["properties"].as_object_mut().ok_or(Error::Swagger)?;
            props.remove("InvDatums");
            props.remove("MaksTermins");
        }
        "pvnsv3" => {
            // The format guide names both C1 and I for deregistration.
            // Exclude that case until the JSON contract is established.
            let reason = &mut root["properties"]["IesniegsanasIemesls"];
            if reason["type"] != "string" || reason.get("enum").is_some() {
                return Err(Error::Swagger);
            }
            reason["enum"] = json!(["C2", "C3", "J", "M", "Z", "C_MVU"]);
            reason["description"] = json!("Submission reason. Deregistration is unsupported.");
            require(root, "IesniegsanasIemesls")?;
            if root["properties"]["IzslegsanasDatums"]["type"] != "string" {
                return Err(Error::Swagger);
            }
            root["properties"]
                .as_object_mut()
                .ok_or(Error::Swagger)?
                .remove("IzslegsanasDatums");
        }
        "pvnav2" => {
            if root["properties"]["RefundPeriod"]["$ref"] != "#/definitions/PVNAv2.RefundPeriod" {
                return Err(Error::Swagger);
            }
            require(root, "RefundPeriod")?;
            let period = &mut defs["PVNAv2.RefundPeriod"];
            for key in ["StartDate", "EndDate"] {
                date(period, key)?;
                require(period, key)?;
            }
        }
        "pvngv2" => {
            if root["properties"]["PVN4"]["$ref"] != "#/definitions/PVNGv2.PVN4" {
                return Err(Error::Swagger);
            }
            require(root, "PVN4")?;
            let section = &mut defs["PVNGv2.PVN4"];
            if section["properties"]["R2"]["type"] != "number"
                || section["properties"]["R1"]["type"] != "number"
            {
                return Err(Error::Swagger);
            }
            // VID computes R1. Only R2 is supplied by the filer.
            section["properties"]
                .as_object_mut()
                .ok_or(Error::Swagger)?
                .remove("R1");
            require(section, "R2")?;
        }
        "uinniv2" => {
            if root["properties"]["Tabula"]["items"]["$ref"] != "#/definitions/UINNIv2.R"
                || root["properties"]["ParskGads"]["type"] != "integer"
                || root["properties"]["ParskMen"]["type"] != "string"
                || root["properties"]["ParskMen"].get("pattern").is_some()
            {
                return Err(Error::Swagger);
            }
            for k in ["TaksNo", "TaksLidz"] {
                date(root, k)?
            }
            root["required"]
                .as_array_mut()
                .ok_or(Error::Swagger)?
                .retain(|k| k != "ParskGads");
            root["properties"]["ParskMen"]["pattern"] = json!("^(0[1-9]|1[0-2])$");
            root["properties"]["ParskGads"]["minimum"] = json!(1000);
            root["properties"]["ParskGads"]["maximum"] = json!(9999);
            root["oneOf"] = json!([
                {"required":["ParskGads","ParskMen"],"properties":{"TaksNo":false,"TaksLidz":false}},
                {"required":["TaksNo","TaksLidz"],"properties":{"ParskGads":false,"ParskMen":false}}
            ]);
            // VID calculates the missing amount from these two required inputs.
            let row = &defs["UINNIv2.R"];
            for k in ["Ienakumi", "NodoklaLikme"] {
                if row["properties"][k]["type"] != "number"
                    || !row["required"]
                        .as_array()
                        .is_some_and(|r| r.iter().any(|v| v == k))
                {
                    return Err(Error::Swagger);
                }
            }
        }
        "tsrnv1" => {
            for key in TIMES {
                text_format(root, key, "local-date-time")?;
                require(root, key)?;
            }
        }
        _ => unreachable!(),
    }
    schema
        .as_object_mut()
        .ok_or(Error::Swagger)?
        .remove("x-unresolved-required");
    Ok(())
}

fn require(def: &mut Value, key: &str) -> Result<(), Error> {
    let fields = def
        .as_object_mut()
        .ok_or(Error::Swagger)?
        .entry("required")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or(Error::Swagger)?;
    if !fields.iter().any(|k| k == key) {
        fields.push(json!(key))
    }
    Ok(())
}

fn text_format(def: &mut Value, key: &str, format: &str) -> Result<(), Error> {
    let prop = &mut def["properties"][key];
    if prop["type"] != "string" || prop.get("format").is_some() {
        return Err(Error::Swagger);
    }
    prop["format"] = json!(format);
    Ok(())
}

fn date(def: &mut Value, key: &str) -> Result<(), Error> {
    text_format(def, key, "calendar-date")
}

pub(super) fn check_order(code: &str, data: &Value) -> Result<(), Error> {
    let (obj, start, end) = match code {
        "pvnav2" => (&data["RefundPeriod"], "StartDate", "EndDate"),
        "uinniv2" => (data, "TaksNo", "TaksLidz"),
        "tsrnv1" => (data, TIMES[1], TIMES[2]),
        _ => return Ok(()),
    };
    if let (Some(a), Some(b)) = (obj[start].as_str(), obj[end].as_str())
        && a.trim_end_matches("T00:00:00") > b.trim_end_matches("T00:00:00")
    {
        return Err(Error::Schema(format!("{start} must be on or before {end}")));
    }
    Ok(())
}
