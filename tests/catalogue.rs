use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

#[test]
fn stdio_catalogue() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vid-eds-mcp"))
        .current_dir("tests/fixtures")
        .env_remove("VID_EDS_KEY")
        .env("VID_EDS_SPEC_FILE", "spec.json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut send = |msg: Value| {
        writeln!(child.stdin.as_mut().unwrap(), "{msg}").unwrap();
        if msg.get("id").is_none() {
            return Value::Null;
        }
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["id"], msg["id"]);
        response["result"].clone()
    };
    send(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
    );
    send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let tools = send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let tools = tools["tools"].as_array().unwrap();
    for name in [
        "list_get_operations",
        "list_document_states",
        "list_documents",
        "get_document",
        "get_document_content",
        "list_departments",
        "list_officials",
        "get_budget_payment_status",
        "list_payment_transactions",
        "list_official_positions",
        "list_dependents",
        "list_employee_work_periods",
        "list_residency_certificates",
        "list_tax_books",
        "list_taxi_carriages",
    ] {
        let tool = tools
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap_or_else(|| panic!("Missing MCP tool {name}"));
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
    for (id, args, total, path) in [
        (3, json!({}), 2, "/b"),
        (4, json!({"query":"PĀR"}), 1, "/b"),
        (5, json!({"offset":1}), 2, "/c"),
    ] {
        let result = send(
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"list_get_operations","arguments":args}}),
        );
        let data = &result["structuredContent"];
        assert_eq!(data["total"], total);
        assert_eq!(data["entries"][0]["path"], path);
    }
    let missing = send(
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"list_document_states","arguments":{}}}),
    );
    assert_eq!(missing["isError"], true);
    assert!(
        missing["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("VID_EDS_KEY")
    );
    let invalid = send(
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"list_documents","arguments":{"limit":101}}}),
    );
    assert_eq!(invalid["isError"], true);
    assert!(
        invalid["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("limit")
    );
    child.stdin.take();
    assert!(child.wait().unwrap().success());
}
