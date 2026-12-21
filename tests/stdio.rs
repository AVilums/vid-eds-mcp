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
fn universal_tools_and_read_policy() {
    session(false, |send| {
        let list = send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 4);
        for name in [
            "list_operations",
            "get_operation",
            "execute_read",
            "preview_action",
        ] {
            assert!(
                tools
                    .iter()
                    .any(|t| t["name"] == name && t["annotations"]["readOnlyHint"] == true)
            );
        }
        let mut call = |name: &str, args: Value| {
            send(
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":name,"arguments":args}}),
            )
        };
        let schema = call("get_operation", json!({"operation":"GET /api/doc"}));
        assert_eq!(
            schema["result"]["structuredContent"]["input_schema"]["properties"]["limit"]["maximum"],
            100
        );
        for (op, input, reason) in [
            ("GET /api/doc/states", json!({}), "VID_EDS_KEY"),
            ("GET /api/doc", json!({"limit":101}), "limit"),
            ("GET /api/doc/{id}/validate", json!({"id":1}), "approved"),
            ("GET /api/doc/{id}/submit", json!({"id":1}), "approved"),
            ("GET /api/doc/newv1/{id}", json!({"id":1}), "approved"),
            ("POST /api/doc/mnv6", json!({}), "approved"),
            ("GET /api/doc/../auth", json!({}), "approved"),
        ] {
            let reply = call("execute_read", json!({"operation":op,"input":input}));
            assert_eq!(reply["result"]["isError"], true);
            assert!(
                reply["result"]["content"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains(reason)
            );
        }
        assert_eq!(
            call("execute_action", json!({}))["error"]["message"],
            "Unknown tool"
        );
    })
}

#[test]
fn single_use_confirmation_and_independent_action_policy() {
    session(true, |send| {
        let op = "GET /api/doc/{id}/validate";
        let mut call = |name: &str, args: Value| {
            send(
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":name,"arguments":args}}),
            )
        };
        let preview = call("preview_action", json!({"operation":op,"input":{"id":42}}));
        let token = &preview["result"]["structuredContent"]["preview_id"];
        assert!(token.is_string());
        for (id, confirm, expected) in [
            (42, false, "Confirm"),
            (43, true, "changed"),
            (42, true, "VID_EDS_KEY"),
            (42, true, "used"),
        ] {
            let result = call(
                "execute_action",
                json!({"operation":op,"input":{"id":id},"confirm":confirm,"preview_id":token}),
            );
            assert!(
                result["result"]["content"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains(expected)
            );
        }
        for key in [
            "POST /api/auth",
            "DELETE /api/doc/{id}",
            "POST /api/doc/newv1",
            "GET /api/doc/{id}/submit",
        ] {
            let r = call("preview_action", json!({"operation":key,"input":{}}));
            assert_eq!(r["result"]["isError"], true);
        }
    })
}
