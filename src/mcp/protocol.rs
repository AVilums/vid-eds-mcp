//! MCP over JSON-RPC: the handshake, the tool list and tool calls.

use super::Registry;
use serde_json::{Value, json};

/// Protocol revisions this server answers, oldest first. From 2026-07-28 on,
/// clients send their version with each request instead of `initialize`.
pub(super) const VERSIONS: [&str; 4] = ["2024-11-05", "2025-06-18", "2025-11-25", "2026-07-28"];
const LAST_WITH_INITIALIZE: &str = "2025-11-25";

const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const UNSUPPORTED_VERSION: i64 = -32022;

fn server_info() -> Value {
    json!({
        "name": env!("CARGO_PKG_NAME"),
        "version": env!("CARGO_PKG_VERSION"),
        "websiteUrl": env!("CARGO_PKG_HOMEPAGE")
    })
}

/// Answers one JSON-RPC message. Notifications and client responses get no reply.
fn handle<C>(tools: &Registry<C>, message: &Value) -> Option<Value> {
    let invalid = || Some(error(&Value::Null, INVALID_REQUEST, "Invalid request"));
    if message["jsonrpc"] != "2.0" {
        return invalid();
    }
    let Some(id) = message.get("id") else {
        return if message["method"].is_string() {
            None
        } else {
            invalid()
        };
    };
    if !(id.is_string() || id.is_i64() || id.is_u64()) {
        return invalid();
    }
    let Some(method) = message["method"].as_str() else {
        let is_response = message.get("result").is_some() || message.get("error").is_some();
        return (!is_response).then(|| error(id, INVALID_REQUEST, "Invalid request"));
    };
    let params = &message["params"];
    if message.get("params").is_some() && !params.is_object() {
        return Some(error(id, INVALID_PARAMS, "Expected an object for params"));
    }
    // Clients without a handshake name their revision in each request.
    let revision = params["_meta"]["io.modelcontextprotocol/protocolVersion"].as_str();
    if let Some(revision) = revision.filter(|v| !VERSIONS.contains(v)) {
        let mut reply = error(
            id,
            UNSUPPORTED_VERSION,
            &format!("Unsupported protocol version {revision}"),
        );
        reply["error"]["data"] = json!({"supportedVersions": VERSIONS});
        return Some(reply);
    }
    let result = match method {
        "initialize" => {
            let requested = params["protocolVersion"].as_str().unwrap_or_default();
            let agreed = if VERSIONS.contains(&requested) && requested < LAST_WITH_INITIALIZE {
                requested
            } else {
                LAST_WITH_INITIALIZE
            };
            Ok(json!({
                "protocolVersion": agreed,
                "capabilities": {"tools": {}},
                "serverInfo": server_info()
            }))
        }
        "server/discover" => Ok(json!({
            "supportedVersions": VERSIONS,
            "capabilities": {"tools": {}},
            "ttlMs": 0,
            "cacheScope": "private",
            "_meta": {"io.modelcontextprotocol/serverInfo": server_info()}
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tools.list()),
        "tools/call" => tools
            .call(params)
            .map_err(|message| (INVALID_PARAMS, message.into())),
        _ => Err((METHOD_NOT_FOUND, format!("Method not found: {method}"))),
    };
    Some(match result {
        Ok(mut result) => {
            // Revisions without initialize expect every result to say it is
            // final, and lists to say how long they may be cached.
            if method == "server/discover" || revision.is_some_and(|v| v > LAST_WITH_INITIALIZE) {
                result["resultType"] = json!("complete");
                if method == "tools/list" {
                    result["ttlMs"] = json!(0);
                    result["cacheScope"] = json!("private");
                }
            }
            let mut response = json!({"jsonrpc": "2.0", "id": id});
            response["result"] = result;
            response
        }
        Err((code, message)) => error(id, code, &message),
    })
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

// A discarded message has no safely recoverable request ID.
pub(super) fn message_too_large() -> Value {
    error(&Value::Null, -32000, "MCP message exceeds 1 MiB")
}

/// One MCP request per message. A batch could trigger unbounded upstream calls.
pub(super) fn respond<C>(tools: &Registry<C>, bytes: &[u8]) -> Option<String> {
    let reply = match serde_json::from_slice::<Value>(bytes) {
        Ok(message) => handle(tools, &message)?,
        Err(_) => error(&Value::Null, -32700, "Parse error"),
    };
    Some(reply.to_string())
}
