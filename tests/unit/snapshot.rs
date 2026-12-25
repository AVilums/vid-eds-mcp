use super::*;

#[test]
#[ignore = "uses the local, untracked VID Swagger snapshot"]
fn audit_snapshot() {
    let spec = std::fs::read("docs/swagger.json").unwrap();
    let catalog = Arc::new(Catalog::parse(&spec).unwrap());
    let eds = Eds::new(Settings {
        drafts_enabled: true,
        validation_enabled: true,
        submission_enabled: true,
        deletion_enabled: true,
        ..Settings::default()
    });
    let missing: Vec<_> = catalog
        .operations
        .keys()
        .filter(|key| {
            let route = crate::eds::Route::parse(key);
            !route.is_read() && !route.action_enabled(&eds)
        })
        .map(String::as_str)
        .collect();

    assert_eq!(
        missing,
        [
            "DELETE /api/auth",
            "POST /api/auth",
            "POST /api/auth/refresh"
        ]
    );
    for key in [VALIDATE, SUBMIT, DELETE] {
        let schema = crate::eds::Route::parse(key)
            .document_action_schema(&catalog)
            .unwrap();
        crate::swagger::validate(&schema, &json!({"id":42})).unwrap();
    }
    *eds.catalog.lock().unwrap() = Some(catalog.clone());
    let mut total = 0;
    let mut warnings = 0;
    for op in catalog
        .operations
        .keys()
        .filter(|op| op.starts_with("POST /api/doc/"))
    {
        let schema = crate::eds::routes::draft_schema(&catalog, op)
            .unwrap_or_else(|_| panic!("unsupported schema {op}"));
        let root = &schema["definitions"][schema["$ref"]
            .as_str()
            .unwrap()
            .trim_start_matches("#/definitions/")];
        let mut data = json!({});
        for k in root["required"].as_array().into_iter().flatten() {
            let name = k.as_str().unwrap();
            let prop = &root["properties"][name];
            data[name] = match name {
                "Epasts" => json!("test@example.invalid"),
                "ParskMen" if prop["type"] == "string" => json!("07"),
                "LikmesDatums" => json!("2026-03-01"),
                "RefundPeriod" => json!({"StartDate":"2025-01-01","EndDate":"2025-12-31"}),
                "PVN4" => json!({"R2":10}),
                "IesniegsanasVeids" => json!(1),
                "TransportRegNum" => json!("AB123"),
                "VaditajaRegNum" => json!("TV-12345"),
                _ => match prop["type"].as_str().unwrap() {
                    "string" => prop["enum"].get(0).cloned().unwrap_or(json!("1")),
                    "integer" => prop.get("minimum").cloned().unwrap_or(json!(2026)),
                    "number" => json!(1),
                    "array" => json!([]),
                    "boolean" => json!(true),
                    _ => panic!("unsupported synthetic input {op} {name}"),
                },
            };
        }
        if op.ends_with("/asprv1") {
            data["PiegadesDokumentaNumurs"] = json!(1);
        }
        let result = eds
            .preview_action(op, &data)
            .unwrap_or_else(|e| panic!("{op} {e}"));
        assert!(result["preview_id"].is_string(), "{op}");
        let warned = schema.get("x-unresolved-required").is_some();
        assert_eq!(result["warning"].is_string(), warned, "{op}");
        warnings += usize::from(warned);
        total += 1;
    }
    assert!(
        total >= 73,
        "expected at least the 73 reviewed draft routes, got {total}"
    );
    eprintln!("{total} draft previews, {warnings} with unresolved fields");
}
