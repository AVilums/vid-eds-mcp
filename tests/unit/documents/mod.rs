use super::*;
use crate::config::Settings;

#[test]
fn states_contract() {
    let eds = Eds::new(Settings {
        key: Some("dummy".into()),
        ..Settings::default()
    });
    let request = eds.states_request().unwrap();
    assert_eq!(request.path, "/api/doc/states");
    let states = serde_json::from_slice::<Vec<DocumentState>>(
        r#"[{"Key":1,"Value":"Kļūdains"},{"Key":5,"Value":"Iesniegts"}]"#.as_bytes(),
    )
    .unwrap();
    assert_eq!(states[0].name, "Kļūdains");
    assert_eq!(states[1].id, 5);
    assert_eq!(states[1].name, "Iesniegts");
    assert!(serde_json::from_slice::<Vec<DocumentState>>(b"[{}]").is_err());
}

fn query() -> DocumentQuery {
    DocumentQuery {
        limit: 1,
        offset: 0,
        id: None,
        submitted_from: None,
        submitted_until: None,
        period_from: None,
        period_until: None,
        created_from: None,
        created_until: None,
        document_type: None,
        status_id: None,
    }
}

#[test]
fn documents_request_encodes_filters() {
    let eds = Eds::new(Settings {
        key: Some("dummy".into()),
        ..Settings::default()
    });
    let request = eds
        .documents_request(&DocumentQuery {
            limit: 10,
            offset: 20,
            status_id: Some(0),
            document_type: Some("A&B".into()),
            created_from: Some("2024-02-29".into()),
            ..query()
        })
        .unwrap();
    assert_eq!(
        request.path,
        "/api/doc?statussId=0&dokumentaVeidsKods=A%26B&izveidotsNo=2024-02-29&atgrieztIerakstus=10&izlaistIerakstus=20"
    );
}

#[test]
fn documents_request_separates_submission_dates_from_tax_period() {
    let eds = Eds::new(Settings {
        key: Some("dummy".into()),
        ..Settings::default()
    });
    let request = eds
        .documents_request(&DocumentQuery {
            id: Some(42),
            created_until: Some("2025-04-03".into()),
            submitted_from: Some("2025-04-04".into()),
            submitted_until: Some("2025-04-15".into()),
            period_from: Some("2025-01-01".into()),
            period_until: Some("2025-03-31".into()),
            ..query()
        })
        .unwrap();
    assert_eq!(
        request.path,
        concat!(
            "/api/doc?id=42&izveidotsLidz=2025-04-03",
            "&iesniegtsNo=2025-04-04&iesniegtsLidz=2025-04-15",
            "&periodsNo=2025-01-01&periodsLidz=2025-03-31",
            "&atgrieztIerakstus=1&izlaistIerakstus=0"
        )
    );
}

#[test]
fn rejects_invalid_filters() {
    for input in [
        DocumentQuery {
            id: Some(0),
            ..query()
        },
        DocumentQuery {
            submitted_until: Some("2025-02-29".into()),
            ..query()
        },
        DocumentQuery {
            period_from: Some("2025-13-01".into()),
            ..query()
        },
        DocumentQuery {
            submitted_from: Some("2025-04-01".into()),
            submitted_until: Some("2025-03-31".into()),
            ..query()
        },
        DocumentQuery {
            period_from: Some("2025-04-01".into()),
            period_until: Some("2025-03-31".into()),
            ..query()
        },
        DocumentQuery {
            limit: 0,
            ..query()
        },
        DocumentQuery {
            limit: 101,
            ..query()
        },
        DocumentQuery {
            offset: -1,
            ..query()
        },
        DocumentQuery {
            offset: i32::MAX,
            ..query()
        },
        DocumentQuery {
            created_from: Some("2025-02-29".into()),
            ..query()
        },
        DocumentQuery {
            created_from: Some("2025-02-01".into()),
            created_until: Some("2025-01-31".into()),
            ..query()
        },
    ] {
        assert!(input.validate().is_err())
    }
}

#[test]
fn page_exposes_only_metadata() {
    let bytes = br#"[{
        "Id":42,"DokumentaVeids":"Example","Izveidots":"2025-01-01",
        "StatussId":2,"Statuss":"Accepted","IrBridinajumi":false,
        "VarIesniegt":false,"VarDzest":false,"IrSanemtasAtbildes":true,
        "Arhivets":true,"Papildinformacija":"Example note",
        "SanemtasAtbildes":[{"Teksts":"private"}]
    }]"#;
    let page = document_page(
        serde_json::from_slice(bytes).unwrap(),
        &DocumentQuery {
            offset: 3,
            ..query()
        },
    )
    .unwrap();
    assert_eq!(page.next_offset, Some(4));
    let document = &serde_json::to_value(&page).unwrap()["documents"][0];
    assert_eq!(document["id"], 42);
    assert_eq!(document["can_submit"], false);
    assert_eq!(document["can_delete"], false);
    assert_eq!(document["has_responses"], true);
    assert_eq!(document["archived"], true);
    assert_eq!(document["additional_info"], "Example note");
    assert!(!serde_json::to_string(&page).unwrap().contains("private"));
    assert_eq!(document_page(vec![], &query()).unwrap().next_offset, None);
    assert_eq!(
        document_page(
            serde_json::from_slice(bytes).unwrap(),
            &DocumentQuery {
                limit: 10,
                ..query()
            }
        )
        .unwrap()
        .next_offset,
        None
    );
    assert!(serde_json::from_slice::<Vec<Document>>(b"[{}]").is_err());
}

#[test]
fn document_request_uses_only_the_numeric_id() {
    let eds = Eds::new(Settings {
        key: Some("dummy".into()),
        ..Settings::default()
    });
    for id in [-1, 0] {
        assert!(matches!(
            eds.document_request(id),
            Err(Error::InvalidInput(_))
        ));
    }
    let request = eds.document_request(42).unwrap();
    assert_eq!(request.path, "/api/doc/42");
}

#[test]
fn document_details_include_optional_feedback() {
    let mut raw = serde_json::json!({
        "Id":42,"DokumentaVeids":"Example","Izveidots":"2026-01-01",
        "StatussId":7,"Statuss":"Noraidīts","IrBridinajumi":true,
        "ParbaudesRezultats":{"Kluda":["Error"],"Bridinajums":["Warning"]},
        "SanemtasAtbildes":[{"Tips":"Example","Datums":"2026-01-02","Teksts":"Reply"}],
        "Papildinformacija":"Example note","VarDzest":true,"Arhivets":false
    });
    let details: DocumentDetails = serde_json::from_value(raw.clone()).unwrap();
    let result = serde_json::to_value(details).unwrap();
    assert_eq!(result["id"], 42);
    assert_eq!(result["validation"]["errors"][0], "Error");
    assert_eq!(result["validation"]["warnings"][0], "Warning");
    assert_eq!(result["responses"][0]["text"], "Reply");
    assert_eq!(result["additional_info"], "Example note");
    assert_eq!(result["can_delete"], true);
    assert_eq!(result["archived"], false);
    assert!(result["can_submit"].is_null());
    raw["ParbaudesRezultats"] = serde_json::Value::Null;
    raw.as_object_mut().unwrap().remove("SanemtasAtbildes");
    let empty: DocumentDetails = serde_json::from_value(raw).unwrap();
    assert!(empty.validation.is_none() && empty.responses.is_none());
}

#[test]
fn content_routes_accept_versioned_forms_and_the_vat_refund_alias() {
    for (version, route) in [
        ("DokPVNv7", "pvnv7"),
        ("DK1v3", "dk1v3"),
        ("VATRefundApplication", "pvnav2"),
        ("DokPVNv10", "pvnv10"),
    ] {
        assert_eq!(content_route(version).as_deref(), Some(route));
    }
}

#[test]
fn content_routes_reject_actions_and_malformed_versions() {
    for version in [
        "submit",
        "validate",
        "../doc/42/submit",
        "doc/pvnv7",
        "pvnv7?x=1",
        "pvn%2fv7",
        "Dokv1",
        "42v1",
        "DokPVNv",
        "pvnv0",
        "pvnv-1",
        "pvnv7x",
    ] {
        assert_eq!(content_route(version), None, "{version}");
    }
}

#[test]
fn content_omits_file_bytes() {
    let mut content =
        serde_json::json!({"rows":[{"Saturs":"encoded","FileContent":"encoded","amount":42}]});
    omit_file_data(&mut content);
    assert_eq!(content, serde_json::json!({"rows":[{"amount":42}]}));
}
