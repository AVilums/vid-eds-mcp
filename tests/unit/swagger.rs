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
        let enabled = |key: &str| crate::eds::Route::parse(key).action_enabled(&eds);
        assert_eq!(enabled("POST /api/doc/mnv6"), drafts);
        assert_eq!(enabled(crate::eds::operation::VALIDATE), !drafts);
        assert!(!enabled("GET /api/doc/{id}/submit"));
        assert!(!enabled("POST /api/doc/newv1"));
        assert!(!enabled("DELETE /api/doc/{id}"));
    }
}

fn period_schema(code: &str, required: Value, month: Value) -> Value {
    let key = format!("POST /api/doc/{code}");
    let name = format!("{code}.Model");
    let op = json!({
        "parameters":[{"in":"body","required":true,"schema":{"$ref":format!("#/definitions/{name}")}}],
        "responses":{"201":{"schema":{"type":"integer"}}}
    });
    let model = json!({"type":"object","required":required,"properties":{
        "ParskGads":{"type":"integer"},
        "ParskMen":month,
        "IesniegsanasVeids":{"type":"integer"},
        "ParskCeturksnis":{"type":"integer","minimum":1,"maximum":4},
        "TaksPusgads":{"type":"integer"}
    }});
    let catalog = Catalog {
        operations: BTreeMap::from([(key.clone(), op)]),
        definitions: json!({(name):model}),
    };
    forms::draft_schema(&catalog, &key).unwrap()
}

#[test]
fn monthly_forms_require_the_two_digit_wire_code() {
    for code in ["ddzv3", "ddzv4", "ddzv5", "inrv2", "inrv3", "zslv1"] {
        let schema = period_schema(
            code,
            json!(["ParskGads", "TaksMenesis"]),
            json!({"type":"string"}),
        );
        assert!(schema.get("x-unresolved-required").is_none());
        for month in ["01", "07", "12"] {
            validate(&schema, &json!({"ParskGads":2026,"ParskMen":month})).unwrap();
        }
        for bad in [json!("00"), json!("13"), json!("7"), json!(7), Value::Null] {
            assert!(validate(&schema, &json!({"ParskGads":2026,"ParskMen":bad})).is_err());
        }
        assert!(validate(&schema, &json!({"ParskGads":2026,"TaksMenesis":"07"})).is_err());
        assert!(validate(&schema, &json!({"ParskGads":26,"ParskMen":"07"})).is_err());
    }
}

#[test]
fn vat_period_is_month_or_quarter() {
    let schema = period_schema(
        "pvnv7",
        json!(["ParskGads", "TaksPeriodsNo", "TaksPeriodsLidz"]),
        json!({"type":"integer","minimum":0,"maximum":12}),
    );
    assert!(schema.get("x-unresolved-required").is_none());
    for (field, max) in [("ParskMen", 12), ("ParskCeturksnis", 4)] {
        for n in [0, 1, max, max + 1] {
            assert_eq!(
                validate(&schema, &json!({"ParskGads":2026,(field):n})).is_ok(),
                n >= 1 && n <= max
            );
        }
    }
    for bad in [
        json!({"ParskGads":2026}),
        json!({"ParskGads":2026,"ParskMen":1,"ParskCeturksnis":1}),
        json!({"ParskGads":2026,"ParskMen":"01"}),
        json!({"ParskGads":2026,"ParskMen":1,"TaksPusgads":1}),
    ] {
        assert!(validate(&schema, &bad).is_err());
    }
}

#[test]
fn unexpected_versions_fields_and_types_stay_blocked() {
    for (code, kind, missing) in [
        ("ddzv5", "integer", "TaksMenesis"),
        ("uinniv2", "string", "TaksMenesis"),
        ("ddzv5", "string", "Other"),
    ] {
        let schema = period_schema(
            code,
            json!(["ParskGads", "TaksMenesis", "Other"]),
            json!({"type":kind}),
        );
        assert!(
            schema["x-unresolved-required"]
                .as_array()
                .unwrap()
                .contains(&json!(format!("{code}.Model.{missing}")))
        );
    }
    let schema = period_schema(
        "pvnv7",
        json!(["ParskGads", "TaksPeriodsNo"]),
        json!({"type":"integer","minimum":0,"maximum":12}),
    );
    assert!(schema.get("x-unresolved-required").is_some());
}

fn excise_schema(code: &str, dated: bool, maximum: u8) -> Value {
    let key = format!("POST /api/doc/{code}");
    let name = format!("{code}.Model");
    let op = json!({
        "parameters":[{"in":"body","required":true,"schema":{"$ref":format!("#/definitions/{name}")}}],
        "responses":{"201":{"schema":{"type":"integer"}}}
    });
    let mut model = json!({"type":"object","required":["TaxationDateTo","Gads","Menesis","Epasts"],"properties":{
        "Gads":{"type":"integer"},
        "Menesis":{"type":"integer","minimum":0,"maximum":maximum},
        "Epasts":{"type":"string"}
    }});
    if dated {
        model["required"]
            .as_array_mut()
            .unwrap()
            .push(json!("Datums"));
        model["properties"]["Datums"] = json!({"type":"string"});
    }
    let catalog = Catalog {
        operations: BTreeMap::from([(key.clone(), op)]),
        definitions: json!({(name):model}),
    };
    forms::draft_schema(&catalog, &key).unwrap()
}

#[test]
fn excise_requires_a_complete_month_or_a_real_date() {
    let schema = excise_schema("anav6", true, 12);
    assert!(schema.get("x-unresolved-required").is_none());
    let check = |mut period: Value| {
        period["Epasts"] = json!("sample@example.invalid");
        validate(&schema, &period)
    };
    for good in [
        json!({"Gads":2024,"Menesis":12}),
        json!({"Datums":"2024-02-29"}),
        json!({"Datums":"2024-02-29T00:00:00"}),
    ] {
        assert!(
            validate(&schema, &good).is_err(),
            "unrelated required field"
        );
        check(good).unwrap();
    }
    for bad in [
        json!({}),
        json!({"Gads":2024}),
        json!({"Menesis":2}),
        json!({"Gads":2024,"Menesis":0}),
        json!({"Gads":2024,"Menesis":13}),
        json!({"Gads":24,"Menesis":2}),
        json!({"Datums":"2023-02-29"}),
        json!({"Datums":"2024-02-29T01:00:00"}),
        json!({"Gads":2024,"Datums":"2024-02-29"}),
        json!({"Menesis":2,"Datums":"2024-02-29"}),
        json!({"Gads":2024,"Menesis":2,"Datums":"2024-02-29"}),
        json!({"Gads":2024,"Menesis":2,"TaxationDateTo":"2024-02-29"}),
    ] {
        assert!(check(bad).is_err());
    }
}

#[test]
fn natural_gas_is_monthly_and_unknown_contracts_remain_blocked() {
    for code in ["andv3", "andv5"] {
        let schema = excise_schema(code, false, 12);
        assert!(schema.get("x-unresolved-required").is_none());
        validate(
            &schema,
            &json!({"Epasts":"test@example.invalid","Gads":2025,"Menesis":1}),
        )
        .unwrap();
        assert!(
            validate(
                &schema,
                &json!({"Epasts":"test@example.invalid","Datums":"2025-01-01"})
            )
            .is_err()
        );
    }
    for schema in [
        excise_schema("andv5", true, 12),
        excise_schema("antv4", false, 12),
        excise_schema("antv4", true, 13),
        excise_schema("pvnav2", true, 12),
    ] {
        assert!(schema.get("x-unresolved-required").is_some());
    }
}

#[test]
fn annual_period_and_original_only_are_specific_to_pfpisk() {
    for code in ["pvnv6", "pfpiskv3", "pfpiskv4"] {
        let schema = period_schema(
            code,
            json!([
                "ParskGads",
                "IesniegsanasVeids",
                "TaksPeriodsNo",
                "TaksPeriodsLidz"
            ]),
            json!({"type":"integer","minimum":0,"maximum":12}),
        );
        assert!(schema.get("x-unresolved-required").is_none());
        let original = json!({"ParskGads":2022,"IesniegsanasVeids":1,"ParskMen":0});
        assert_eq!(validate(&schema, &original).is_ok(), code != "pvnv6");
        validate(
            &schema,
            &json!({"ParskGads":2022,"IesniegsanasVeids":1,"ParskCeturksnis":1}),
        )
        .unwrap();
        if code.starts_with("pfpisk") {
            for kind in [2, 12, 22] {
                assert!(
                    validate(
                        &schema,
                        &json!({"ParskGads":2022,"IesniegsanasVeids":kind,"ParskMen":1})
                    )
                    .is_err()
                );
            }
        }
    }
}

#[test]
fn local_timestamp_needs_a_calendar_day_and_exact_time() {
    let rule = json!({"type":"string","format":"local-date-time"});
    validate(&rule, &json!("2024-02-29T23:59:59")).unwrap();
    for invalid in [
        "2025-02-29T00:00:00",
        "2024-01-01",
        "2024-01-01T24:00:00",
        "2024-01-01T12:30:00Z",
    ] {
        assert!(validate(&rule, &json!(invalid)).is_err());
    }
}

#[test]
fn payment_notice_excludes_unresolved_deregistration_and_contract_drift() {
    let op = "POST /api/doc/pvnsv3";
    let mut catalog=Catalog::parse(json!({
        "swagger":"2.0","paths":{"/api/doc/pvnsv3":{"post":{
          "parameters":[{"in":"body","required":true,"schema":{"$ref":"#/definitions/PVNSv3.PVNSv3Model"}}],
          "responses":{"201":{"schema":{"type":"integer"}}}
        }}},"definitions":{"PVNSv3.PVNSv3Model":{"type":"object","required":["IzslegsanasDatumsTicks"],"properties":{
          "IesniegsanasIemesls":{"type":"string"},"IzslegsanasDatums":{"type":"string"}
        }}}}).to_string().as_bytes()).unwrap();
    let schema = forms::draft_schema(&catalog, op).unwrap();
    assert!(schema.get("x-unresolved-required").is_none());
    validate(&schema, &json!({"IesniegsanasIemesls":"C2"})).unwrap();
    for bad in [
        json!({"IesniegsanasIemesls":"C1"}),
        json!({"IesniegsanasIemesls":"I"}),
        json!({"IesniegsanasIemesls":"C2","IzslegsanasDatums":"2025-01-01"}),
    ] {
        assert!(validate(&schema, &bad).is_err());
    }
    catalog.definitions["PVNSv3.PVNSv3Model"]["required"] =
        json!(["IzslegsanasDatumsTicks", "NewField"]);
    assert!(
        forms::draft_schema(&catalog, op)
            .unwrap()
            .get("x-unresolved-required")
            .is_some()
    );
}
