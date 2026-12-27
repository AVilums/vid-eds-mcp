use super::*;

#[test]
fn discovery_combines_terms_across_native_fields() {
    let matches = |query| {
        matches_query(
            query,
            "GET /api/reports/employeeworkperiods",
            "Ziņas par darba ņēmējiem, darbinieku darba periodi",
            "Employees",
        )
    };
    assert!(matches("period  darbiniek"));
    assert!(matches("employees ņēmēj get"));
    assert!(!matches("period maksājum"));
    assert!(!matches("post /api/reports/employeeworkperiods"));
    let read = local_read("local/attachments").unwrap();
    assert!(matches_query("pielikumi", read.key, read.summary, ""));
}

#[test]
fn tool_schemas_are_reused() {
    let schema = |name| (TOOLS.iter().find(|tool| tool.name == name).unwrap().schema)();
    assert!(std::ptr::eq(
        schema("execute_read"),
        schema("preview_action")
    ));
    for tool in TOOLS {
        assert!(std::ptr::eq((tool.schema)(), (tool.schema)()));
    }
}
