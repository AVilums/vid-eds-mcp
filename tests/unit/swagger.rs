use super::*;
use crate::config::Settings;
use crate::eds::Eds;

fn schema() -> Value {
    let catalog=Catalog::parse(json!({
        "swagger":"2.0",
        "paths":{"/api/doc/mmkv1":{"post":{"parameters":[{"in":"body","required":true,"schema":{"$ref":"#/definitions/MMKv1.Model"}}],"responses":{"201":{"schema":{"type":"integer"}}}}}},
        "definitions":{
            "MMKv1.Model":{"type":"object","required":["Id","Rows","Missing","NmrKods"],"properties":{
                "Id":{"type":"integer","readOnly":true},"NmrKods":{"type":"string"},
                "Rows":{"type":"array","items":{"$ref":"#/definitions/Row"}},
                "File":{"type":"string","format":"byte"},
                "Code":{"type":"string","enum":["a","b"]},
                "Count":{"type":"integer","format":"int32","minimum":1},
                "Amount":{"type":"number","format":"double"}
            }},
            "Row":{"type":"object","required":["NmrKods"],"properties":{
                "NmrKods":{"type":"string","maxLength":5,"pattern":"^X[0-9]+$"},
                "Hidden":{"type":"boolean","readOnly":true}
            }},
            "Unused":{"type":"object","properties":{}}
        }
    }).to_string().as_bytes()).unwrap();
    catalog.input_schema("POST /api/doc/mmkv1").unwrap().clone()
}

#[test]
fn filters_output_fields_but_keeps_nested_identifiers() {
    let s = schema();
    assert_eq!(s["definitions"].as_object().unwrap().len(), 2);
    let root = &s["definitions"]["MMKv1.Model"];
    assert_eq!(s["x-unresolved-required"], json!(["MMKv1.Model.Missing"]));
    assert_eq!(root["required"], json!(["Rows"]));
    assert!(root["properties"].get("NmrKods").is_none());
    let mut input = json!({"Rows":[{"NmrKods":"X1"}],"Count":1,"Code":"a","File":"AQ=="});
    input["Amount"] = serde_json::from_str("123456789.123456789").unwrap();
    validate(&s, &input).unwrap();
    assert_eq!(input["Amount"].to_string(), "123456789.123456789");
    for (key, value) in [
        ("NmrKods", json!("private")),
        ("Id", json!(1)),
        ("Count", json!(2147483648_i64)),
        ("Count", json!(0)),
        ("Count", json!(1.5)),
        ("Code", json!("private")),
        ("Amount", json!("private")),
        ("File", json!("!!")),
        ("Rows", json!([{}])),
        ("Rows", json!([{"NmrKods":"X12345"}])),
        ("Rows", json!([{"NmrKods":"private"}])),
        ("Rows", json!([{"NmrKods":"X1","Hidden":true}])),
        ("private", json!(1)),
    ] {
        let mut bad = input.clone();
        bad[key] = value;
        let error = validate(&s, &bad).unwrap_err();
        assert!(!error.contains("private"));
    }
}

#[test]
fn method_and_path_disambiguate_ids_and_incomplete_contracts_fail() {
    let spec = json!({"swagger":"2.0","paths":{
        "/api/doc":{"get":{"operationId":"Doc_Get"}},
        "/api/doc/{id}":{"get":{"operationId":"Doc_Get"}},
        "/api/doc/newv1":{"post":{}}
    },"definitions":{}});
    let catalog = Catalog::parse(spec.to_string().as_bytes()).unwrap();
    assert_eq!(catalog.operations.len(), 3);
    assert!(catalog.input_schema("POST /api/doc/newv1").is_err());
    assert!(Catalog::parse(b"{}").is_none());
}

#[test]
fn no_external_refs_or_unsupported_constraints() {
    for field in [
        json!({"$ref":"https://example.invalid"}),
        json!({"$ref":"#/definitions/Missing"}),
        json!({"type":"string","oneOf":[]}),
        json!({"type":"array","items":{"type":"string","oneOf":[]}}),
        json!({"type":"array","items":{"type":"array"}}),
    ] {
        let catalog = Catalog {
            operations: BTreeMap::new(),
            definitions: json!({"Root":{"type":"object","properties":{"field":field}}}),
        };
        let op = json!({"parameters":[{"in":"body","required":true,"schema":{"$ref":"#/definitions/Root"}}]});
        assert!(catalog.body_schema(&op, |_| false).is_none());
    }
}

#[test]
fn enabling_one_action_never_enables_another() {
    for drafts in [false, true] {
        let eds = Eds::new(Settings {
            drafts_enabled: drafts,
            validation_enabled: !drafts,
            ..Settings::default()
        });
        let enabled = |key: &str| crate::eds::Route::parse(key).action_enabled(&eds);
        assert_eq!(enabled("POST /api/doc/mnv6"), drafts);
        assert_eq!(enabled("GET /api/doc/{id}/validate"), !drafts);
        assert!(!enabled("GET /api/doc/{id}/submit"));
        assert_eq!(enabled("POST /api/doc/newv1"), drafts);
        assert!(!enabled("DELETE /api/doc/{id}"));
    }
}

#[test]
fn dynamic_routes_require_one_versioned_segment() {
    use crate::eds::Route;
    for code in [
        "auth",
        "validate",
        "submit",
        "v1",
        "aV2",
        "../av1",
        "a/bv1",
        "av0",
        "av01",
        "av1?x=bv1",
        "av1#bv1",
        "av1\n",
        "āv1",
        "av١",
        "1av2",
    ] {
        for key in [
            format!("POST /api/doc/{code}"),
            format!("GET /api/doc/{code}/{{id}}"),
        ] {
            assert!(matches!(Route::parse(&key), Route::Unsupported), "{key}");
        }
    }
}

#[test]
fn dynamic_drafts_require_matching_models_and_creation_status() {
    let mut spec = json!({"swagger":"2.0","paths":{"/api/doc/futurev12":{"post":{
        "parameters":[{"in":"body","required":true,"schema":{"$ref":"#/definitions/Futurev12.Body"}}],
        "responses":{"201":{"schema":{"type":"integer"}}}
    }}},"definitions":{"Futurev12.Body":{"type":"object","properties":{"Amount":{"type":"number"}}}}});
    let resolves = |spec: &Value| {
        Catalog::parse(spec.to_string().as_bytes())
            .unwrap()
            .input_schema("POST /api/doc/futurev12")
            .is_ok()
    };
    assert!(resolves(&spec));
    let catalog = Catalog::parse(spec.to_string().as_bytes()).unwrap();
    let key = "POST /api/doc/futurev12";
    let first = catalog.input_schema(key).unwrap();
    assert!(std::ptr::eq(first, catalog.input_schema(key).unwrap()));
    spec["paths"]["/api/doc/futurev12"]["post"]["responses"]["201"]["schema"]["type"] =
        json!("string");
    assert!(!resolves(&spec));
    spec["paths"]["/api/doc/futurev12"]["post"]["responses"]["201"]["schema"]["type"] =
        json!("integer");
    spec["definitions"]["Other.Body"] = spec["definitions"]["Futurev12.Body"].clone();
    spec["paths"]["/api/doc/futurev12"]["post"]["parameters"][0]["schema"]["$ref"] =
        json!("#/definitions/Other.Body");
    assert!(!resolves(&spec));
}

#[test]
fn numeric_bounds_use_exact_json_values() {
    let parse = |s: &str| serde_json::from_str::<Value>(s).unwrap();
    let percent = json!({"type":"number","minimum":0,"maximum":100});
    for input in [
        "0",
        "-0.00",
        "1e-400",
        "99.999999999999999",
        "100.00",
        "1e2",
    ] {
        assert!(validate(&percent, &parse(input)).is_ok(), "{input}");
    }
    for input in [
        "100.000000000000001",
        "1.00000000000000001e2",
        "-1e-400",
        "1e400",
    ] {
        assert!(validate(&percent, &parse(input)).is_err(), "{input}");
    }

    let negative = parse(r#"{"type":"number","minimum":-0.125,"maximum":-0.01}"#);
    assert!(validate(&negative, &parse("-1250e-4")).is_ok());
    assert!(validate(&negative, &parse("-0.125000000000000001")).is_err());
    assert!(validate(&negative, &parse("-0.00999999999999999999")).is_err());

    let integer = json!({"type":"integer","maximum":9007199254740992_i64});
    assert!(validate(&integer, &json!(9007199254740992_i64)).is_ok());
    assert!(validate(&integer, &json!(9007199254740993_i64)).is_err());
}

#[test]
fn validation_paths_stop_before_unknown_keys_and_omit_values() {
    let schema = schema();
    for (input, message) in [
        (json!([]), "Invalid input at /: expected object"),
        (
            json!({"Rows":[{"NmrKods":"X1","private":"secret"}]}),
            "Invalid input at /Rows/0: unknown or non-writable field",
        ),
        (
            json!({"Rows":[{"NmrKods":"X1"},{"NmrKods":"bad"}]}),
            "Invalid input at /Rows/1/NmrKods: pattern mismatch",
        ),
    ] {
        assert_eq!(validate(&schema, &input).unwrap_err(), message);
    }
}
