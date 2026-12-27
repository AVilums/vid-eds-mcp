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
fn content_omits_file_bytes() {
    let mut content =
        serde_json::json!({"rows":[{"Saturs":"encoded","FileContent":"encoded","amount":42}]});
    omit_file_data(&mut content);
    assert_eq!(content, serde_json::json!({"rows":[{"amount":42}]}));
}
