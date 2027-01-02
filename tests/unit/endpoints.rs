use super::*;
use crate::swagger::Catalog;

fn prepare_fixture(key: &str, op: &Value, input: &mut Value) -> Result<(), Error> {
    prepare(key, &schema(key, op)?, input)
}

fn params(names: &[(&str, &str, bool)]) -> Value {
    let mut list = Vec::new();
    for &(name, kind, required) in names {
        let mut field = json!({"name":name,"type":kind,"in":"query","required":required});
        if kind == "integer" {
            field["format"] = json!("int32")
        }
        list.push(field);
    }
    json!({"parameters":list})
}

#[test]
fn payments_require_valid_dates_and_encode_native_query() {
    let op = params(&[
        ("periodsNo", "string", true),
        ("periodsLidz", "string", true),
        (OFFSET, "integer", true),
        (LIMIT, "integer", true),
        ("saistibasDokumentaNr", "string", false),
    ]);
    let mut valid = json!({"periodsNo":"2024-02-29","periodsLidz":"2024-03-01","saistibasDokumentaNr":"A+B & C"});
    prepare_fixture(PAYMENTS, &op, &mut valid).unwrap();
    assert_eq!(
        serde_urlencoded::to_string(swagger::read::query(&valid).unwrap()).unwrap(),
        "atgrieztIerakstus=10&izlaistIerakstus=0&periodsLidz=2024-03-01&periodsNo=2024-02-29&saistibasDokumentaNr=A%2BB+%26+C"
    );
    for (field, val) in [
        (OFFSET, json!(-1)),
        (LIMIT, json!(101)),
        (LIMIT, json!(0)),
        (OFFSET, json!(i32::MAX)),
        ("periodsNo", json!("2020-12-31")),
        ("periodsNo", json!("2023-02-29")),
        ("periodsNo", json!("2025-01-01")),
        ("periodsLidz", json!("2024-03-01T00:00:00")),
        ("saistibasDokumentaNr", json!("  ")),
        ("limit", json!(3)),
    ] {
        let mut bad = valid.clone();
        bad[field] = val;
        assert!(prepare_fixture(PAYMENTS, &op, &mut bad).is_err(), "{field}");
    }
    assert!(prepare_fixture(PAYMENTS, &op, &mut json!({})).is_err());
}

#[test]
fn native_paging_and_current_official_defaults() {
    let op = params(&[
        ("aktuals", "boolean", false),
        (OFFSET, "integer", false),
        (LIMIT, "integer", false),
    ]);
    for mut args in [json!({}), json!({"aktuals":null,"atgrieztIerakstus":null})] {
        prepare_fixture("GET /api/officials", &op, &mut args).unwrap();
        assert_eq!(
            args,
            json!({"aktuals":true,"atgrieztIerakstus":10,"izlaistIerakstus":0})
        );
    }
    let mut args = json!({"aktuals":false});
    prepare_fixture("GET /api/officials", &op, &mut args).unwrap();
    assert_eq!(args["aktuals"], false);
}

#[test]
fn date_filters_are_independent() {
    for (a, b) in RANGES {
        let op = params(&[(a, "string", false), (b, "string", false)]);
        assert!(
            prepare_fixture("test", &op, &mut json!({(a):"2025-01-01",(b):"2024-12-31"})).is_err()
        );
        assert!(prepare_fixture("test", &op, &mut json!({(b):"2025-02-29"})).is_err());
        prepare_fixture("test", &op, &mut json!({(a):"2025-01-01"})).unwrap();
    }
}

#[test]
fn taxbook_flags_and_optional_filters() {
    let mut op = params(&[
        ("pmnmIzmainas", "integer", false),
        ("iesniedzejs", "string", false),
    ]);
    op["parameters"][1]["maxLength"] = json!(11);
    for value in [json!(3), json!(false), json!("0")] {
        assert!(prepare_fixture("test", &op, &mut json!({"pmnmIzmainas":value})).is_err());
    }
    for value in ["", "  ", "123456789012"] {
        assert!(prepare_fixture("test", &op, &mut json!({"iesniedzejs":value})).is_err());
    }
    prepare_fixture(
        "test",
        &op,
        &mut json!({"pmnmIzmainas":0,"iesniedzejs":"001"}),
    )
    .unwrap();
}

#[test]
fn native_page_metadata_and_dictionary_search() {
    let input = json!({(OFFSET):2,(LIMIT):1});
    for (key, field) in [(PAYMENTS, "Transakcijas"), (TAXI, "Parvadajumi")] {
        assert_eq!(
            page(key, &input, json!({(field):[{}]})).unwrap()["next_offset"],
            3
        );
        assert!(page(key, &input, json!({(field):[]})).unwrap()["next_offset"].is_null());
        assert!(page(key, &input, json!({(field):[{},{}]})).is_err());
    }
    assert_eq!(
        page("GET /api/doc", &input, json!([{}])).unwrap(),
        json!({"data":[{}],"next_offset":3})
    );
    let rows = json!([
        {"Key":"1","Value":"Ārsts"},
        {"Key":"2","Value":"Ārste"},
        {"Key":"3","Value":"Other"}
    ]);
    let blank = json!({"query":"  ",(LIMIT):1,(OFFSET):1});
    assert_eq!(
        page(POSITIONS, &blank, rows.clone()).unwrap(),
        json!({"data":[{"Key":"2","Value":"Ārste"}],"total":3,"next_offset":2})
    );
    let mut q = json!({"query":"āR",(LIMIT):1});
    prepare_fixture(POSITIONS, &json!({}), &mut q).unwrap();
    let result = page(POSITIONS, &q, rows).unwrap();
    assert_eq!(
        result,
        json!({"data":[{"Key":"1","Value":"Ārsts"}],"total":2,"next_offset":1})
    );
}

#[test]
fn response_filter_preserves_precision_and_drops_unknown_fields() {
    let catalog=Catalog::parse(json!({"swagger":"2.0","paths":{"/test":{"get":{}}},
        "definitions":{"Reports.TaxiCarriages.Result":{"properties":{"Parvadajumi":{"type":"array","items":{"$ref":"#/definitions/Reports.TaxiCarriages.Parvadajums"}}}},
        "Reports.TaxiCarriages.Parvadajums":{"properties":{"AutovaditajaPersonasKods":{"type":"string"},"BrauksanasMaksa":{"type":"number"},"NewField":{"type":"string"}}}}}).to_string().as_bytes()).unwrap();
    let rule = json!({"$ref":"#/definitions/Reports.TaxiCarriages.Result"});
    let mut data:Value=serde_json::from_str(r#"{"Parvadajumi":[{"BrauksanasMaksa":123456789012345.67,"AutovaditajaPersonasKods":"private","NewField":"private","Unexpected":"private"}]}"#).unwrap();
    catalog
        .filter_response(&rule, &mut data, &mut fields::report)
        .unwrap();
    assert_eq!(
        data.to_string(),
        r#"{"Parvadajumi":[{"BrauksanasMaksa":123456789012345.67}]}"#
    );
    for mut malformed in [
        json!({}),
        json!({"Parvadajumi":null}),
        json!({"Parvadajumi":[{"BrauksanasMaksa":{"hidden":1}}]}),
    ] {
        assert!(
            catalog
                .filter_response(&rule, &mut malformed, &mut fields::report)
                .is_none()
        );
    }
}

#[test]
fn invalid_locations_and_defaults_fail_closed() {
    let mut op = params(&[("id", "integer", true)]);
    let key = "GET /api/doc/{id}";
    assert!(schema(key, &op).is_err());
    op["parameters"][0]["in"] = json!("path");
    prepare_fixture(key, &op, &mut json!({"id":42})).unwrap();
    assert!(prepare_fixture(key, &op, &mut json!({"id":0})).is_err());
    assert!(prepare_fixture(key, &op, &mut json!({"id":"42/submit"})).is_err());
    op["parameters"][0]["in"] = json!("header");
    assert!(schema(key, &op).is_err());
    assert!(schema(PAYMENTS, &json!({})).is_err());
}

#[test]
#[ignore = "uses the local, untracked VID Swagger snapshot"]
fn audit_read_contracts() {
    let bytes = std::fs::read(".local/swagger.json").unwrap();
    let catalog = Catalog::parse(&bytes).unwrap();
    let spec: Value = serde_json::from_slice(&bytes).unwrap();
    // Build both sides independently of the runtime filters. A missing business
    // field must fail this audit just as an unexpected private field would.
    fn example(rule: &Value, defs: &Value) -> (Value, Value) {
        if let Some(parts) = rule["allOf"].as_array() {
            assert_eq!(parts.len(), 1);
            return example(&parts[0], defs);
        }
        if let Some(reference) = rule["$ref"].as_str() {
            let model = reference.strip_prefix("#/definitions/").unwrap();
            let mut raw = json!({"Undocumented":"private"});
            let mut expected = json!({});
            for (key, prop) in defs[model]["properties"].as_object().unwrap() {
                let (input, output) = example(prop, defs);
                raw[key] = input;
                let hidden = key.ends_with("PersonasKods")
                    || key.ends_with("PersKods")
                    || key.to_ascii_lowercase().ends_with("nmrkods")
                    || matches!(
                        key.as_str(),
                        "UID" | "SamKods" | "NsKods" | "TinCode" | "CitsPersonasRegNumurs"
                    )
                    || (model.starts_with("MNv") && model.ends_with(".R3") && key == "Kods")
                    || prop["format"] == "byte"
                    || prop["items"]["format"] == "byte";
                if !hidden {
                    expected[key] = output;
                }
            }
            return (raw, expected);
        }
        let value = match rule["type"].as_str().unwrap() {
            "array" => {
                let (raw, expected) = example(&rule["items"], defs);
                return (json!([raw]), json!([expected]));
            }
            "integer" => json!(1),
            "boolean" => json!(false),
            "number" => json!(1.25),
            "string" => json!("example"),
            _ => panic!("unsupported field"),
        };
        (value.clone(), value)
    }
    let mut count = 0;
    for (key, operation) in &catalog.operations {
        let op = &operation.spec;
        if !Route::parse(key).is_read() {
            continue;
        }
        count += 1;
        let s = catalog
            .input_schema(key)
            .unwrap_or_else(|_| panic!("{key}"));
        let mut input = json!({});
        for k in s["required"].as_array().unwrap() {
            let name = k.as_str().unwrap();
            input[name] = if name == "id" {
                json!(42)
            } else {
                json!("2025-01-01")
            };
        }
        prepare(key, s, &mut input).unwrap_or_else(|e| panic!("{key} {e}"));
        let rule = &op["responses"]["200"]["schema"];
        let (mut value, expected) = example(rule, &spec["definitions"]);
        if let Route::Content(code) = Route::parse(key) {
            assert_eq!(catalog.content_schema(code).unwrap(), rule);
            catalog
                .filter_response(rule, &mut value, &mut fields::form)
                .unwrap_or_else(|| panic!("{key}"));
            assert_eq!(value["Id"], 1, "{key}");
        } else {
            catalog
                .filter_response(rule, &mut value, &mut fields::report)
                .unwrap_or_else(|| panic!("{key}"));
        }
        assert_eq!(value, expected, "{key}");
        page(key, &input, value).unwrap();
    }
    assert!(
        count >= 86,
        "expected at least the 86 reviewed reads, got {count}"
    );
}

#[test]
fn schema_cache_is_shared_across_readers_and_isolated_between_catalogs() {
    let parse = |op: Value| {
        let spec = json!({"swagger":"2.0","definitions":{},"paths":{"/api/doc/{id}":{"get":op}}});
        Catalog::parse(spec.to_string().as_bytes()).unwrap()
    };
    let key = routes::DETAILS;
    let valid =
        parse(json!({"parameters":[{"name":"id","type":"integer","in":"path","required":true}]}));
    let invalid = parse(json!({}));
    for _ in 0..2 {
        assert!(matches!(invalid.input_schema(key), Err(Error::Swagger)));
    }
    assert_eq!(invalid.operations[key].input_schema.get(), Some(&None));
    std::thread::scope(|scope| {
        let lookup = || valid.input_schema(key).unwrap();
        let other = scope.spawn(lookup);
        assert!(std::ptr::eq(lookup(), other.join().unwrap()));
    });
    let schema = valid.input_schema(key).unwrap();
    assert!(prepare(key, schema, &mut json!({"id":0})).is_err());
    prepare(key, schema, &mut json!({"id":1})).unwrap();
}

#[test]
#[ignore = "local read schema benchmark, run with --release --ignored --nocapture"]
fn benchmark_read_schemas() {
    use std::{hint::black_box, time::Instant};
    let bytes = std::fs::read(".local/swagger.json").unwrap();
    let mut catalog = Catalog::parse(&bytes).unwrap();
    let keys: Vec<_> = catalog
        .operations
        .keys()
        .filter(|k| Route::parse(k).is_read())
        .cloned()
        .collect();
    assert!(!keys.is_empty());
    let mut cold = Vec::new();
    let mut warm = Vec::new();
    for _ in 0..31 {
        for op in catalog.operations.values_mut() {
            op.input_schema.take();
        }
        let pass = || {
            for key in &keys {
                black_box(catalog.input_schema(black_box(key)).unwrap());
            }
        };
        let start = Instant::now();
        pass();
        cold.push(start.elapsed());
        let start = Instant::now();
        for _ in 0..100 {
            pass();
        }
        warm.push(start.elapsed() / 100);
    }
    cold.sort();
    warm.sort();
    eprintln!(
        "{} read schemas, median per full pass: cold {:?}, warm {:?}",
        keys.len(),
        cold[15],
        warm[15]
    );
}
