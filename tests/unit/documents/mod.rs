use super::*;

#[test]
fn document_request_uses_only_the_numeric_id() {
    for id in [-1, 0] {
        assert!(matches!(document_path(id), Err(Error::InvalidInput(_))));
    }
    assert_eq!(document_path(42).unwrap(), "doc/42");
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
fn form_fields_keep_exact_values_and_hide_nested_identifiers_and_files() {
    let spec = json!({"swagger":"2.0","paths":{"/test":{"get":{}}},"definitions":{
        "Form":{"properties":{
            "Id":{"type":"integer"},"UID":{"type":"string"},"NmrKods":{"type":"string"},
            "Row":{"allOf":[{"$ref":"#/definitions/Row"}]},
            "Employees":{"type":"array","items":{"$ref":"#/definitions/MNv6.R3"}}
        }},
        "MNv6.R3":{"properties":{"Kods":{"type":"string"},"Amount":{"type":"number"}}},
        "Row":{"properties":{"Kods":{"type":"string"},
            "Amount":{"type":"number"},"Optional":{"type":"string"},
            "PersonasKods":{"type":"string"},"CitsPersKods":{"type":"string"},
            "FileContent":{"type":"string"},"Saturs":{"type":"string"},
            "NewBlob":{"type":"string","format":"byte"},
            "Files":{"type":"array","items":{"type":"string","format":"binary"}}
        }}
    }});
    let catalog = Catalog::parse(spec.to_string().as_bytes()).unwrap();
    let rule = json!({"$ref":"#/definitions/Form"});
    let mut form: Value = serde_json::from_str(
        r#"{
        "Employees":[{"Kods":"private","Amount":42}], "Id":42, "UID":"private", "NmrKods":"private", "Row":{
            "Amount":123456789012345.670, "Kods":"001", "Optional":null,
            "PersonasKods":"private", "CitsPersKods":"private", "Unexpected":"private",
            "FileContent":"private", "Saturs":"private", "NewBlob":"private", "Files":["private"]
        }
    }"#,
    )
    .unwrap();
    catalog
        .filter_response(&rule, &mut form, &mut fields::form)
        .unwrap();
    assert_eq!(
        form.to_string(),
        r#"{"Employees":[{"Amount":42}],"Id":42,"Row":{"Amount":123456789012345.670,"Kods":"001","Optional":null}}"#
    );
    form["Row"]["Amount"] = json!({"hidden":"private"});
    assert!(
        catalog
            .filter_response(&rule, &mut form, &mut fields::form)
            .is_none()
    );
}

#[test]
fn filtered_document_list_rejects_an_unrelated_record() {
    let catalog =
        Catalog::parse(br#"{"swagger":"2.0","paths":{"/test":{"get":{}}},"definitions":{}}"#)
            .unwrap();
    let mut docs = json!([{"Id":42},{"Id":43}]);
    assert!(matches!(
        enrich_document_list(&catalog, Some(&json!(42)), &mut docs),
        Err(Error::InvalidResponse)
    ));
    enrich_document_list(&catalog, None, &mut docs).unwrap();
    assert_eq!(docs[1]["content_available"], false);
}
