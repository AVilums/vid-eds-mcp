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
    let schema = |name| TOOLS.iter().find(|tool| tool.name == name).unwrap().schema;
    assert!(std::ptr::eq(
        schema("execute_read"),
        schema("preview_action")
    ));
    assert!(std::ptr::eq(
        local_read("local/content").unwrap().schema,
        local_read("local/attachments").unwrap().schema
    ));
}

#[test]
fn each_tool_advertises_its_handler_input() {
    for (name, expected) in [
        ("list_operations", schema::<List>()),
        ("get_operation", schema::<Operation>()),
        ("execute_read", schema::<Call>()),
        ("preview_action", schema::<Call>()),
        ("execute_action", schema::<Confirm>()),
    ] {
        let tool = TOOLS.iter().find(|t| t.name == name).unwrap();
        assert_eq!(LazyLock::force(tool.schema), &expected, "{name}");
    }
}
