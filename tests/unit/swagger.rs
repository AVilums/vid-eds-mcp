use super::*;
use crate::config::Settings;
use crate::eds::{Eds, forms};

fn schema() -> Value {
    let catalog=Catalog::parse(json!({
        "swagger":"2.0",
        "paths":{"/api/doc/mmkv1":{"post":{"parameters":[{"in":"body","required":true,"schema":{"$ref":"#/definitions/MMKv1.Model"}}],"responses":{"201":{"schema":{"type":"integer"}}}}}},
        "definitions":{
            "MMKv1.Model":{"type":"object","required":["Id","Rows"],"properties":{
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
    forms::draft_schema(&catalog, "POST /api/doc/mmkv1").unwrap()
}

#[test]
fn filters_output_fields_but_keeps_nested_identifiers() {
    let s = schema();
    assert_eq!(s["definitions"].as_object().unwrap().len(), 2);
    let root = &s["definitions"]["MMKv1.Model"];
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
fn method_and_path_disambiguate_ids_and_new_operations_have_no_authority() {
    let spec = json!({"swagger":"2.0","paths":{
        "/api/doc":{"get":{"operationId":"Doc_Get"}},
        "/api/doc/{id}":{"get":{"operationId":"Doc_Get"}},
        "/api/doc/newv1":{"post":{}}
    },"definitions":{}});
    let catalog = Catalog::parse(spec.to_string().as_bytes()).unwrap();
    assert_eq!(catalog.operations.len(), 3);
    assert!(forms::draft_schema(&catalog, "POST /api/doc/newv1").is_err());
    assert!(Catalog::parse(b"{}").is_none());
}

#[test]
fn no_external_refs_or_unsupported_constraints() {
    for field in [
        json!({"$ref":"https://example.invalid"}),
        json!({"$ref":"#/definitions/Missing"}),
        json!({"type":"string","oneOf":[]}),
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
        assert_eq!(eds.action_enabled("POST /api/doc/mnv6"), drafts);
        assert_eq!(eds.action_enabled(forms::VALIDATE), !drafts);
        assert!(!eds.action_enabled("GET /api/doc/{id}/submit"));
        assert!(!eds.action_enabled("POST /api/doc/newv1"));
        assert!(!eds.action_enabled("DELETE /api/doc/{id}"));
    }
}
