use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

fn session(enabled: bool, test: impl FnOnce(&mut dyn FnMut(Value) -> Value)) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vid-eds-mcp"))
        .current_dir("tests")
        .env_remove("VID_EDS_KEY")
        // Legacy configurations must never authorize submission.
        .env("VID_EDS_ENABLE_SUBMISSION", "true")
        .env("VID_EDS_ENABLE_DELETION", "false")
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
    let init = send(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
    );
    assert_eq!(
        init["result"]["serverInfo"]["websiteUrl"],
        env!("CARGO_PKG_HOMEPAGE")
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
            let tool = tools.iter().find(|t| t["name"] == name).unwrap();
            assert_eq!(
                tool["annotations"],
                json!({
                    "readOnlyHint": true,
                    "destructiveHint": false,
                    "idempotentHint": name != "preview_action",
                    "openWorldHint": false
                }),
                "{name}"
            );
        }
        let mut call = |name: &str, args: Value| {
            send(
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":name,"arguments":args}}),
            )
        };
        for op in ["local/content", "local/attachments", "local/attachment"] {
            let reply = call("get_operation", json!({"operation":op}));
            let helper = &reply["result"]["structuredContent"];
            assert_eq!(helper["operation"], op);
            assert_eq!(helper["access"], "read");
            assert_eq!(helper["enabled"], true);
            let schema = &helper["input_schema"];
            assert_eq!(schema["properties"]["id"]["minimum"], 1);
            assert_eq!(schema["additionalProperties"], false);
            let required = schema["required"].as_array().unwrap();
            assert!(required.contains(&json!("id")));
            assert_eq!(
                required.contains(&json!("attachment_id")),
                op == "local/attachment"
            );
        }
        for (op, input, reason) in [
            ("local/content", json!({"id":0}), "positive"),
            ("local/content", json!({"id":42}), "VID_EDS_KEY"),
            ("GET /api/doc/{id}/validate", json!({"id":1}), "approved"),
            ("DELETE /api/doc/{id}", json!({"id":1}), "approved"),
            ("GET /api/doc/{id}/submit", json!({"id":1}), "approved"),
            ("POST /api/doc/{id}/submit", json!({"id":1}), "approved"),
            ("GET /api/doc/newv01/{id}", json!({"id":1}), "approved"),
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
fn confirmation_and_independent_action_policy() {
    session(true, |send| {
        let op = "GET /api/doc/{id}/validate";
        let mut call = |name: &str, args: Value| {
            send(
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":name,"arguments":args}}),
            )
        };
        for action in [
            "GET /api/doc/{id}/submit",
            "POST /api/doc/{id}/submit",
            "DELETE /api/doc/{id}",
        ] {
            let args = json!({"operation":action,"input":{"id":42}});
            let preview = call("preview_action", args);
            if action.ends_with("/submit") {
                assert_eq!(preview["result"]["isError"], true);
            } else {
                assert_eq!(preview["result"]["structuredContent"]["enabled"], false);
                assert!(preview["result"]["structuredContent"]["preview_id"].is_null());
            }
            let denied = call(
                "execute_action",
                json!({"operation":action,"input":{"id":42},"preview_id":"fake","confirm":true}),
            );
            assert_eq!(denied["result"]["isError"], true);
        }
        let token = "invalid";
        for (id, confirm, expected) in [(42, false, "Confirm"), (43, true, "changed")] {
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
            "POST /api/doc/newv01",
            "GET /api/doc/{id}/submit",
        ] {
            let r = call("preview_action", json!({"operation":key,"input":{}}));
            assert_eq!(r["result"]["isError"], true);
        }
    })
}

#[test]
fn stdio_limits_payloads_and_recovers_after_oversized_messages() {
    const LIMIT: usize = 1024 * 1024;
    let mut child = Command::new(env!("CARGO_BIN_EXE_vid-eds-mcp"))
        .current_dir("tests")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for (id, size, ending) in [
        (1, LIMIT, "\n"),
        (2, LIMIT, "\r\n"),
        (3, LIMIT + 1, "\n"),
        (4, LIMIT * 2, "\r\n"),
        (5, 64, "\n"),
        (6, LIMIT, ""),
    ] {
        let ping = json!({"jsonrpc":"2.0","id":id,"method":"ping"}).to_string();
        let mut payload = ping.into_bytes();
        payload.resize(size, b' ');
        // Even a valid request in the discarded tail must never be dispatched.
        if size > LIMIT + 2 {
            payload.extend_from_slice(br#"{"jsonrpc":"2.0","id":99,"method":"ping"}"#);
        }
        payload.extend_from_slice(ending.as_bytes());
        input.write_all(&payload).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let mut ids = Vec::new();
    let mut rejected = 0;
    for line in output.stdout.lines() {
        let response: Value = serde_json::from_str(&line.unwrap()).unwrap();
        if response["id"].is_null() {
            assert_eq!(response["error"]["code"], -32000);
            assert_eq!(response["error"]["message"], "MCP message exceeds 1 MiB");
            rejected += 1;
        } else {
            assert_eq!(response["result"], json!({}));
            ids.push(response["id"].as_u64().unwrap());
        }
    }
    ids.sort_unstable();
    assert_eq!(ids, [1, 2, 5, 6]);
    assert_eq!(rejected, 2);
}

#[test]
fn working_directory_cannot_enable_actions_implicitly() {
    let dir = std::env::temp_dir().join(format!("vid-eds-config-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join(".env"), "VID_EDS_ENABLE_DELETION=true\n").unwrap();

    let lists_action = |args: &[&str]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_vid-eds-mcp"))
            .current_dir(&dir)
            .env_clear()
            .env("VID_EDS_KEY", "dummy")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n")
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
        reply["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "execute_action")
    };
    let implicit = lists_action(&[]);
    let explicit = lists_action(&["--env-file", ".env"]);
    std::fs::remove_dir_all(dir).unwrap();
    assert!(!implicit);
    assert!(explicit);
}

#[test]
fn stdio_fails_when_the_client_closes_stdout() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vid-eds-mcp"))
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    writeln!(
        child.stdin.take().unwrap(),
        "{}",
        json!({"jsonrpc":"2.0","id":1,"method":"ping"})
    )
    .unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(1));
}
