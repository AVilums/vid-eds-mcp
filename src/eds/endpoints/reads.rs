use crate::{
    eds::{
        Eds, Error,
        client::{DEFAULT_JSON_LIMIT, DOCUMENT_STATES_LIMIT},
        forms,
    },
    swagger,
};
use serde_json::{Value, json};

const LIMIT: &str = "atgrieztIerakstus";
const OFFSET: &str = "izlaistIerakstus";
const POSITIONS: &str = "GET /api/officials/positions";
const PAYMENTS: &str = "GET /api/reports/paymenttransactions";
const TAXI: &str = "GET /api/reports/taxicarriages";
const RANGES: [(&str, &str); 5] = [
    ("periodsNo", "periodsLidz"),
    ("iesniegtsNo", "iesniegtsLidz"),
    ("izveidotsNo", "izveidotsLidz"),
    ("datumsNoIntervalsNo", "datumsNoIntervalsLidz"),
    ("datumsLidzIntervalsNo", "datumsLidzIntervalsLidz"),
];

// GET also starts validation and submission. Discovery never grants read access.
pub fn approved(key: &str) -> bool {
    matches!(
        key,
        "GET /api/doc"
            | "GET /api/doc/{id}"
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
            | "GET /api/reports/taxbooks"
    ) || forms::content_code(key).is_some()
}

pub fn schema(key: &str, op: &Value) -> Result<Value, Error> {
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

fn prepare(key: &str, op: &Value, input: &mut Value) -> Result<(), Error> {
    let schema = schema(key, op)?;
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
    swagger::validate(&schema, input).map_err(Error::Schema)?;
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

impl Eds {
    pub fn read(&self, key: &str, mut input: Value) -> Result<Value, Error> {
        if !approved(key) {
            return Err(Error::InvalidInput("Not an approved read operation"));
        }
        let route = key.strip_prefix("GET /api/").ok_or(Error::Swagger)?;
        let catalog = self.catalog()?;
        let op = catalog.operations.get(key).ok_or(Error::Swagger)?;
        prepare(key, op, &mut input)?;
        let mut path = route.to_owned();

        let id = if key.ends_with("/{id}") {
            let id = input["id"]
                .as_i64()
                .and_then(|i| i32::try_from(i).ok())
                .filter(|i| *i > 0)
                .ok_or(Error::InvalidInput("Expected positive id"))?;
            path = route.replace("{id}", &id.to_string());
            input.as_object_mut().ok_or(Error::Swagger)?.remove("id");
            Some(id)
        } else {
            None
        };
        let mut request = self.authenticated(&path)?;
        if key != POSITIONS && input.as_object().is_some_and(|q| !q.is_empty()) {
            request = request.query(&swagger::read::query(&input).ok_or(Error::Swagger)?)?
        }
        let limit = if route == "doc/states" {
            DOCUMENT_STATES_LIMIT
        } else {
            DEFAULT_JSON_LIMIT
        };
        let mut data: Value = request.json_with_limit(limit)?;
        if forms::content_code(key).is_some() {
            if !data.is_object() {
                return Err(Error::InvalidResponse);
            }
            super::documents::omit_file_data(&mut data);
            return Ok(data);
        }
        catalog
            .filter_response(&op["responses"]["200"]["schema"], &mut data, fields)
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

fn page(key: &str, input: &Value, mut data: Value) -> Result<Value, Error> {
    // MCP structuredContent must be an object even when VID returns an array.
    if data.is_array() {
        let mut wrapper = json!({});
        wrapper["data"] = data;
        data = wrapper
    }
    if let Some(limit) = input[LIMIT].as_u64() {
        let offset = input[OFFSET].as_u64().ok_or(Error::Swagger)?;
        let field = match key {
            PAYMENTS => "Transakcijas",
            TAXI => "Parvadajumi",
            _ => "data",
        };
        let rows = data[field].as_array_mut().ok_or(Error::InvalidResponse)?;
        let next = if key == POSITIONS {
            let q = input["query"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            rows.retain(|r| {
                ["Key", "Value"].iter().any(|k| {
                    r[*k]
                        .as_str()
                        .is_some_and(|s| s.to_lowercase().contains(&q))
                })
            });
            let total = rows.len() as u64;
            *rows = rows
                .drain(..)
                .skip(offset as usize)
                .take(limit as usize)
                .collect();
            data["total"] = json!(total);
            offset + limit < total
        } else {
            if rows.len() > limit as usize {
                return Err(Error::InvalidResponse);
            }
            rows.len() == limit as usize
        };
        data["next_offset"] = json!(next.then_some(offset + limit));
    }
    Ok(data)
}

// Reviewed required and optional output keys. An upstream schema change cannot
// silently expose personal codes, even in nested tax-book rows.
fn fields(model: &str) -> Option<(&'static str, &'static str)> {
    const DOC: (&str, &str) = (
        "Id DokumentaVeids Izveidots StatussId Statuss IrBridinajumi",
        "Iesniegts DokumentaVersija PeriodsNo PeriodsLidz Papildinformacija VarIesniegt VarDzest IrSanemtasAtbildes Arhivets",
    );
    Some(match model {
        "Documents.DokumentuSarakstaIeraksts" => DOC,
        "Documents.Dokuments" => (
            DOC.0,
            "Iesniegts DokumentaVersija PeriodsNo PeriodsLidz Papildinformacija VarIesniegt VarDzest IrSanemtasAtbildes Arhivets ParbaudesRezultats SanemtasAtbildes",
        ),
        "Global.MessageModel" => ("", "Kluda Bridinajums Informacija Apstiprinajums"),
        "DocumentsList.ReceivedAnswer" => ("", "Tips Datums Teksts"),
        "KeyValuePair_Int32_String" | "KeyValuePair_String_String" => ("Key Value", ""),
        "Departments.Department" => (
            "Nosaukums RegNr Veids",
            "Datums VeidsTeksts Adrese AdresesSaistiba AdresesSaistibaTeksts",
        ),
        "Officials.Official" => (
            "VardsUzvards AmataKods AmataNosaukums DatumsNo",
            "DatumsLidz Ierednis Aizvieto",
        ),
        "Reports.Dependents.Result" => ("Apgadajamie", ""),
        "Reports.Dependents.Apgadajamais" => ("", "Vards Uzvards DatumsNo DatumsLidz"),
        "Reports.EmployeesWorkPeriods.Result" => (
            "Darbinieki",
            "PieprasijumaIzpildesLaiks StavoklisUz RegistracijasNumurs Nosaukums",
        ),
        "Reports.EmployeesWorkPeriods.EmployeeResult" => ("", "Darbinieks PeriodsNo PeriodsLidz"),
        "Reports.CertificatesOfResidency.Result" => ("RezidentaApliecibas", ""),
        "Reports.CertificatesOfResidency.RezidentaAplieciba" => (
            "",
            "Nosaukums IenakumuVeids RezidencesValsts DatumsNo DatumsLidz",
        ),
        "Reports.Taxbooks.Result" => ("Gramatinas", ""),
        "Reports.Taxbooks.Gramatina" => (
            "VardsUzvards Numurs IzdosanasDatums DatumsNo IzmainuDatums",
            "DatumsLidz Apgadajamie Pensijas PapilduAtvieglojumi IinLikmes PrognozetaisMinimums",
        ),
        "Reports.Taxbooks.Apgadajamais"
        | "Reports.Taxbooks.Pensija"
        | "Reports.Taxbooks.PapilduAtvieglojums"
        | "Reports.Taxbooks.IinLikme"
        | "Reports.Taxbooks.PrognozetaisMinimums" => (
            "Veids DatumsNo IerakstaDatums",
            "DatumsLidz VardsUzvards Summa",
        ),
        "Reports.BudgetPaymentStatus.Result" => (
            "ParadsParmaksa",
            "NakotnesMaksajumi Nodokli NodokliKopa Saistibas SummaNeattiecinata",
        ),
        "Reports.BudgetPaymentStatus.Nodoklis" => (
            "",
            "Veids ParadsParmaksa Pamatsumma NokavejumaNauda SodaNauda SummaNeattiecinata",
        ),
        "Reports.BudgetPaymentStatus.Saistiba" => (
            "",
            "Veids Dokuments PeriodsNo PeriodsLidz AprekinataSumma ParadsParmaksa RaditMuitasPazinojumu",
        ),
        "Reports.PaymentTransactions.Result" => ("Transakcijas", ""),
        "Reports.PaymentTransactions.Transakcija" => (
            "Datums Summa",
            "SaistibasDokumentaNr Aprekins AprekinaPamatojums SaistibasVeids IenemumuVeids BudzetaKlasifikacijasKods SummasVeids MaksajumaUzdevumaNr SaistitaDokumentaNr Info PeriodsNo PeriodsLidz",
        ),
        "Reports.TaxiCarriages.Result" => ("Parvadajumi", ""),
        "Reports.TaxiCarriages.Parvadajums" => (
            "",
            "ParvadatajaRegNr TransportlidzeklaNr SakumaLaiks BeiguLaiks Attalums BrauksanasMaksa NorekinuVeids NorekinuVeidsTeksts SasijasNumurs AbsolutaSummatoraStavoklis Komisija Izveidots",
        ),
        _ => return None,
    })
}
#[cfg(test)]
#[path = "../../../tests/unit/endpoints.rs"]
mod tests;
