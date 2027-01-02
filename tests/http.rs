use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    process::{Child, Command, Stdio},
    time::Duration,
};

const ACCESS: &str = "local-test-only-0123456789abcdef01234567";

fn command() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_vid-eds-mcp"));
    cmd.current_dir("tests")
        .arg("serve")
        .env("VID_EDS_KEY", "dummy")
        .env("VID_EDS_ENABLE_SUBMISSION", "true")
        .env("VID_EDS_ENABLE_DELETION", "true")
        .env("VID_EDS_ENABLE_VALIDATION", "false")
        .env("VID_EDS_BIND", "127.0.0.1:0")
        .env_remove("VID_EDS_ACCESS_KEY")
        .env_remove("VID_EDS_PUBLIC_HOST");
    cmd
}

#[test]
fn http_requires_a_separate_key() {
    for key in ["", "short", ACCESS] {
        let output = command()
            .env("VID_EDS_KEY", ACCESS)
            .env("VID_EDS_ACCESS_KEY", key)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(!String::from_utf8_lossy(&output.stderr).contains(ACCESS));
    }
}

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn authenticated_mcp_over_http() {
    let mut server = Process(
        command()
            .env("VID_EDS_ACCESS_KEY", ACCESS)
            .env("VID_EDS_PUBLIC_HOST", "mcp.example.org")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    BufReader::new(server.0.stderr.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let addr = line.split_whitespace().last().unwrap();
    let send = |host: &str, key: &str, extra: &str, body: &str| {
        let mut tcp = TcpStream::connect(addr).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(tcp,"POST /mcp HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {key}\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        let mut reply = String::new();
        tcp.read_to_string(&mut reply).unwrap();
        assert!(!reply.contains(ACCESS));
        reply
    };
    let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    assert!(send(addr, "dummy", "", list).starts_with("HTTP/1.1 401"));
    for host in [
        "other.example.org",
        "localhost:",
        "localhost:+80",
        "[::1]:65536",
        "[::1",
    ] {
        assert!(
            send(host, ACCESS, "", list).starts_with("HTTP/1.1 403"),
            "{host}"
        );
    }
    for host in ["localhost:8081", "[::1]", "[::1]:8081"] {
        assert!(
            send(host, ACCESS, "", list).starts_with("HTTP/1.1 200"),
            "{host}"
        );
    }
    assert!(
        send(addr, ACCESS, "Origin: https://other.example.org\r\n", list)
            .starts_with("HTTP/1.1 403")
    );
    assert!(send(addr, ACCESS, "Host: localhost\r\n", list).starts_with("HTTP/1.1 400"));
    assert!(
        send(addr, ACCESS, "MCP-Protocol-Version: unknown\r\n", list).starts_with("HTTP/1.1 400")
    );
    let reply = send(
        "mcp.example.org",
        ACCESS,
        "Origin: https://mcp.example.org\r\n",
        list,
    );
    assert!(reply.starts_with("HTTP/1.1 200"));
    let payload: serde_json::Value =
        serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
    let tools = payload["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);
    let execute = tools
        .iter()
        .find(|t| t["name"] == "execute_action")
        .unwrap();
    assert_eq!(
        execute["annotations"],
        serde_json::json!({
            "readOnlyHint": false,
            "destructiveHint": true,
            "idempotentHint": false,
            "openWorldHint": false
        })
    );
    assert!(
        send(
            addr,
            ACCESS,
            "",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
        )
        .starts_with("HTTP/1.1 202")
    );
    let preview = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"preview_action","arguments":{"operation":"GET /api/doc/{id}/validate","input":{"id":42}}}}"#;
    for op in [
        "GET /api/doc/{id}/submit",
        "POST /api/doc/{id}/submit",
        "DELETE /api/doc/{id}",
    ] {
        let body = preview.replace("GET /api/doc/{id}/validate", op);
        let reply = send(
            addr,
            ACCESS,
            "",
            &body.replace("preview_action", "execute_read"),
        );
        assert!(reply.contains("approved read"));
        let reply = send(
            addr,
            ACCESS,
            "",
            &body.replace("preview_action", "execute_action").replace(
                r#""input":"#,
                r#""preview_id":"invalid","confirm":true,"input":"#,
            ),
        );
        if op.ends_with("/submit") {
            assert!(reply.contains("Action disabled or unsupported"));
            assert!(send(addr, ACCESS, "", &body).contains("Unsupported action"));
        } else {
            assert!(reply.contains("Preview expired"));
        }
    }
    let reply = send(addr, ACCESS, "", preview);
    assert!(!reply.contains("example.invalid"));
    let preview: serde_json::Value =
        serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(preview["result"]["structuredContent"]["enabled"], false);
    assert!(preview["result"]["structuredContent"]["preview_id"].is_null());
    let call = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"execute_read","arguments":{"operation":"local/content","input":{"id":0}}}}"#;
    let reply = send(addr, ACCESS, "", call);
    let response: serde_json::Value =
        serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(response["result"]["isError"], true);
    assert_eq!(
        response["result"]["content"][0]["text"],
        "Document ID must be positive"
    );
}
