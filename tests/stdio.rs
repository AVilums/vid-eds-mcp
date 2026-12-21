use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

fn session(enabled: bool, test: impl FnOnce(&mut dyn FnMut(Value) -> Value)) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vid-eds-mcp"))
        .current_dir("tests")
        .env_remove("VID_EDS_KEY")
        .env("VID_EDS_ENABLE_VALIDATION", enabled.to_string())
        .env("VID_EDS_ENABLE_DRAFTS", enabled.to_string())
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
        response
    };
    send(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
    );
    send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    test(&mut send);
    child.stdin.take();
    assert!(child.wait().unwrap().success());
}

#[test]
fn stdio_tools() {
    session(false, |send| {
        let tools = send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
        let tools = tools["result"]["tools"].as_array().unwrap();
        for name in [
            "list_document_states",
            "list_documents",
            "get_document",
            "get_document_content",
            "list_document_attachments",
            "get_document_attachment",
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
        let missing = send(
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_document_states","arguments":{}}}),
        );
        assert_eq!(missing["result"]["isError"], true);
        assert!(
            missing["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("VID_EDS_KEY")
        );
        let invalid = send(
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"list_documents","arguments":{"limit":101}}}),
        );
        assert_eq!(invalid["result"]["isError"], true);
        assert!(
            invalid["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("limit")
        );
    });
}

#[test]
fn validation_requires_opt_in_and_confirmation() {
    for enabled in [false, true] {
        session(enabled, |send| {
            let list = send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
            let tool = list["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == "validate_document");
            assert_eq!(tool.is_some(), enabled);
            if let Some(tool) = tool {
                assert_eq!(tool["annotations"]["readOnlyHint"], false);
            }
            let reply = send(
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
                    "name":"validate_document","arguments":{"id":42,"confirm":!enabled}
                }}),
            );
            if enabled {
                assert_eq!(reply["result"]["isError"], true);
                assert!(
                    reply["result"]["content"][0]["text"]
                        .as_str()
                        .unwrap()
                        .contains("Confirm")
                );
            } else {
                assert_eq!(reply["error"]["message"], "Unknown tool");
            }
        });
    }
}

#[test]
fn draft_preview_is_local_and_creation_requires_opt_in_and_confirmation() {
    for enabled in [false, true] {
        session(enabled, |send| {
            let tools = send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
            let tools = tools["result"]["tools"].as_array().unwrap();
            let create = tools.iter().find(|t| t["name"] == "create_mnv6_draft");
            assert_eq!(create.is_some(), enabled);
            if let Some(tool) = create {
                assert_eq!(tool["annotations"]["readOnlyHint"], false);
            }
            let form = json!({"year":2026,"quarter":1,"email":"test@example.invalid","phone":"dummy","month_1":1.25,"month_2":0,"month_3":0});
            let preview = send(
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"preview_mnv6_draft","arguments":form}}),
            );
            assert_eq!(preview["result"]["isError"], false);
            assert!(!preview.to_string().contains("example.invalid"));
            let id = &preview["result"]["structuredContent"]["preview_id"];
            assert_eq!(id.is_string(), enabled);
            for confirm in [false, true] {
                let reply = send(
                    json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"create_mnv6_draft","arguments":{"form":form,"preview_id":id,"confirm":confirm}}}),
                );
                if enabled {
                    assert_eq!(reply["result"]["isError"], true);
                    assert!(
                        reply["result"]["content"][0]["text"]
                            .as_str()
                            .unwrap()
                            .contains(if confirm { "VID_EDS_KEY" } else { "Confirm" })
                    );
                } else {
                    assert_eq!(reply["error"]["message"], "Unknown tool");
                }
            }
        });
    }
}
