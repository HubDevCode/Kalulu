//! Le stesse operazioni come strumenti MCP, in JSON-RPC 2.0.

use crate::service::{FAILED, Fault, Operations, Permits, call, error_json};
use serde_json::{Map, Value, json};

/// Dalla più nuova: chi ne chiede una sconosciuta riceve questa.
pub const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn text(text: &str, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

/// `None` quando il messaggio non vuole risposta.
pub fn handle(operations: &dyn Operations, body: &str, permits: Permits) -> Option<Value> {
    let Ok(message) = serde_json::from_str::<Value>(body) else {
        return Some(error(Value::Null, -32700, "Parse error"));
    };
    let id = message.get("id").cloned();
    let invalid =
        |id: Option<Value>| Some(error(id.unwrap_or_default(), -32600, "Invalid request"));
    if message.get("jsonrpc") != Some(&json!("2.0")) {
        return invalid(id);
    }
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        // Una risposta a qualcosa che non abbiamo chiesto si ignora.
        let is_reply = message.get("result").or(message.get("error")).is_some();
        return if id.is_some() && is_reply {
            None
        } else {
            invalid(id)
        };
    };
    let id = id?;
    let params = &message["params"];
    let result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str();
            let known = asked.filter(|v| VERSIONS.contains(v));
            json!({
                "protocolVersion": known.unwrap_or(VERSIONS[0]),
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "kalulu", "version": env!("CARGO_PKG_VERSION") },
            })
        }
        "ping" => json!({}),
        "tools/list" => {
            let tools = operations.list().iter().map(
                |o| json!({ "name": o.name, "description": o.description, "inputSchema": o.input }),
            );
            json!({ "tools": tools.collect::<Vec<_>>() })
        }
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let none = Map::new();
            let arguments = params["arguments"].as_object().unwrap_or(&none);
            match call(operations, name, arguments, permits) {
                None => return Some(error(id, -32602, &format!("Unknown tool: {name}"))),
                Some(Ok(value)) => text(&value.to_string(), false),
                Some(Err(Fault::Rejected(message, details))) if details.is_empty() => {
                    text(&message, true)
                }
                Some(Err(Fault::Rejected(message, details))) => {
                    text(&error_json(&message, &details).to_string(), true)
                }
                Some(Err(Fault::Internal(cause))) => {
                    eprintln!("remote control, {name}: {cause}");
                    text(FAILED, true)
                }
            }
        }
        _ => return Some(error(id, -32601, &format!("Method not found: {method}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}
