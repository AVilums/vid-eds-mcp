use super::*;

#[test]
fn discovery_combines_terms_across_native_fields() {
    let matches = |query| {
        matches_query(
            query,
            "GET /api/reports/employeeworkperiods",
            "Ziņas par darba ņēmējiem, darbinieku darba periodi",
            &json!({"operationId":"Employees"}),
        )
    };
    assert!(matches("period  darbiniek"));
    assert!(matches("employees ņēmēj get"));
    assert!(!matches("period maksājum"));
    assert!(!matches("post /api/reports/employeeworkperiods"));
    let (key, summary) = LOCAL
        .iter()
        .find(|(k, _)| *k == "local/attachments")
        .unwrap();
    assert!(matches_query("pielikumi", key, summary, &Value::Null));
}

#[test]
fn tool_schemas_are_reused() {
    for tool in TOOLS {
        assert!(std::ptr::eq((tool.schema)(), (tool.schema)()));
    }
}
