use super::{
    Eds, Error, Route,
    client::{DEFAULT_JSON_LIMIT, EdsRequest},
    routes::{self, PAYMENTS, POSITIONS, TAXI},
};
use crate::swagger;
use serde::Deserialize;
use serde_json::{Value, json};

const DOCUMENT_STATES: &str = "doc/states";
const DOCUMENT_STATES_LIMIT: usize = 64 * 1024;
const FORM_LIMIT: usize = 8 * 1024 * 1024;
const LIMIT: &str = "atgrieztIerakstus";
const OFFSET: &str = "izlaistIerakstus";
const RANGES: [(&str, &str); 5] = [
    ("periodsNo", "periodsLidz"),
    ("iesniegtsNo", "iesniegtsLidz"),
    ("izveidotsNo", "izveidotsLidz"),
    ("datumsNoIntervalsNo", "datumsNoIntervalsLidz"),
    ("datumsLidzIntervalsNo", "datumsLidzIntervalsLidz"),
];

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
        let kind = Route::parse(key);
        if !kind.is_read() {
            return Err(Error::InvalidInput("Not an approved read operation"));
        }
        let route = key.strip_prefix("GET /api/").ok_or(Error::Swagger)?;
        let catalog = self.catalog()?;
        let op = catalog.operations.get(key).ok_or(Error::Swagger)?;
        prepare(key, op, &mut input)?;
        if let Route::Content(code) = kind {
            if !routes::content_contract(code, op, &catalog) {
                return Err(Error::Swagger);
            }
            return self.form_request(document_id(&input)?, code)?.content();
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
        let mut data: Value = request.json_with_limit(limit)?;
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

fn document_id(input: &Value) -> Result<i32, Error> {
    i32::deserialize(&input["id"]).map_err(|_| Error::InvalidInput("Expected positive id"))
}

fn page(key: &str, input: &Value, mut data: Value) -> Result<Value, Error> {
    // MCP structuredContent must be an object even when VID returns an array.
    if data.is_array() {
        let rows = data;
        data = json!({});
        data["data"] = rows;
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
            if !q.is_empty() {
                rows.retain(|r| {
                    ["Key", "Value"].iter().any(|k| {
                        r[*k]
                            .as_str()
                            .is_some_and(|s| s.to_lowercase().contains(&q))
                    })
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

// Document metadata and version lookup are also used by local helpers.
fn validate_document_id(id: i32) -> Result<(), Error> {
    if id <= 0 {
        return Err(Error::InvalidInput("Document ID must be positive"));
    }
    Ok(())
}

#[derive(Deserialize)]
struct Document {
    #[serde(rename = "DokumentaVersija")]
    version: Option<String>,
    #[serde(rename = "Id")]
    id: i32,
}

impl Eds {
    pub(super) fn document_request(&self, id: i32) -> Result<EdsRequest<'_>, Error> {
        validate_document_id(id)?;
        self.authenticated(&format!("doc/{id}"))
    }

    fn listed_document_version(&self, id: i32) -> Result<String, Error> {
        validate_document_id(id)?;
        let documents: Vec<Document> = self
            .authenticated("doc")?
            .query(&[("id", id), ("atgrieztIerakstus", 1)])?
            .json()?;
        let document =
            documents
                .into_iter()
                .find(|doc| doc.id == id)
                .ok_or(Error::InvalidInput(
                    "No accessible EDS document with this ID",
                ))?;
        document
            .version
            .filter(|v| !v.trim().is_empty())
            .ok_or(Error::InvalidResponse)
    }

    // The status command checks the authenticated endpoint without fetching Swagger.
    pub fn document_state_count(&self) -> Result<usize, Error> {
        #[derive(Deserialize)]
        struct DocumentState {
            #[serde(alias = "Key", alias = "key")]
            _id: i32,
            #[serde(alias = "Value", alias = "value")]
            _name: String,
        }

        let states: Vec<DocumentState> = self
            .authenticated(DOCUMENT_STATES)?
            .json_with_limit(DOCUMENT_STATES_LIMIT)?;
        Ok(states.len())
    }
}

// Only derive a single versioned form segment. EDS also uses GET for actions.
pub(super) fn content_route(version: &str) -> Option<String> {
    let version = version.to_ascii_lowercase();
    let code = version.strip_prefix("dok").unwrap_or(&version);
    if code == "vatrefundapplication" {
        return Some("pvnav2".into());
    }

    routes::versioned(code).then(|| code.to_owned())
}

fn omit_file_data(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.remove("Saturs");
            fields.remove("FileContent");
            fields.values_mut().for_each(omit_file_data);
        }
        Value::Array(items) => items.iter_mut().for_each(omit_file_data),
        _ => {}
    }
}

impl Eds {
    pub fn get_document_content(&self, id: i32) -> Result<Value, Error> {
        let (version, request) = self.listed_form_request(id)?;
        let mut result = json!({"id":id,"version":version});
        result["content"] = request.content()?;
        Ok(result)
    }

    pub(super) fn listed_form_request(&self, id: i32) -> Result<(String, EdsRequest<'_>), Error> {
        let version = self.listed_document_version(id)?;
        let code = content_route(&version).ok_or(Error::InvalidInput(
            "No supported EDS content route for this version. Use GET /api/doc/{id} for metadata and feedback.",
        ))?;
        Ok((version, self.form_request(id, &code)?))
    }

    pub(super) fn form_request(&self, id: i32, code: &str) -> Result<EdsRequest<'_>, Error> {
        validate_document_id(id)?;
        self.authenticated(&format!("doc/{code}/{id}"))
    }
}

impl EdsRequest<'_> {
    fn content(self) -> Result<Value, Error> {
        // Embedded files count towards the wire limit, but not the content returned to MCP.
        let mut bytes = self.send(FORM_LIMIT)?.body;
        let mut form = parse_form(&bytes)?;
        omit_file_data(&mut form);
        // Reuse the download buffer for the compact JSON size check.
        bytes.clear();
        serde_json::to_writer(&mut bytes, &form).map_err(|_| Error::InvalidResponse)?;
        if bytes.len() > DEFAULT_JSON_LIMIT {
            return Err(Error::TooLarge);
        }
        Ok(form)
    }

    pub(super) fn full_form(self) -> Result<Value, Error> {
        parse_form(&self.send(FORM_LIMIT)?.body)
    }
}

fn parse_form(bytes: &[u8]) -> Result<Value, Error> {
    let form: Value = serde_json::from_slice(bytes).map_err(|_| Error::InvalidResponse)?;
    if !form.is_object() {
        return Err(Error::InvalidResponse);
    }
    Ok(form)
}

#[cfg(test)]
#[path = "../../tests/unit/documents/mod.rs"]
mod document_tests;
#[cfg(test)]
#[path = "../../tests/unit/endpoints.rs"]
mod query_tests;
