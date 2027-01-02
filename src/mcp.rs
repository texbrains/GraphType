//! MCP stdio, 2025-11-25 handshake. The session owns all edits and transactions.

use crate::session::Session;
use graphtype::messages as msg;
use serde_json::{json, Map, Value};

mod schema;
use schema::tools;

fn call(session: &mut Session, name: &str, args: &Map<String, Value>) -> Result<String, String> {
    if name == "scene.dependencies" {
        let object = args
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| args.len() == 1 && !s.is_empty())
            .ok_or_else(msg::dependency_args)?;
        return Ok(session.dependencies(object)?.to_string());
    }
    let batch = if name == "scene.apply" {
        if args.len() != 3
            || !args.get("revision").is_some_and(Value::is_u64)
            || !args.get("preview").is_some_and(Value::is_boolean)
            || args
                .get("edits")
                .and_then(Value::as_array)
                .is_none_or(Vec::is_empty)
        {
            return Err(msg::batch_args().into());
        }
        Some(Value::Object(args.clone()))
    } else {
        if !args.is_empty() {
            return Err(msg::no_args(name));
        }
        if name == "scene.helperPreview" {
            return Ok(session.request(json!({"op":"helperPreview"}))?.to_string());
        }
        if name == "render.preview" {
            return session.export(graphtype::Format::Svg);
        }
        None
    };
    Ok(session.automate(batch)?.to_string())
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

pub fn respond(session: &mut Session, message: Value) -> Option<Value> {
    let invalid = || Some(error(&Value::Null, -32600, msg::invalid_request()));
    let Some(method) = message["method"].as_str() else {
        return invalid();
    };
    if message["jsonrpc"] != "2.0" {
        return invalid();
    }
    // Notifications have no id and cannot invoke a tool.
    let id = message.get("id")?;
    if !(id.is_string() || id.is_i64() || id.is_u64()) {
        return invalid();
    }
    let bad_params = || Some(error(id, -32602, msg::invalid_params()));
    if message.get("params").is_some_and(|p| !p.is_object()) {
        return bad_params();
    }
    let params = &message["params"];
    let result = match method {
        "initialize" => {
            if !params["protocolVersion"].is_string()
                || !params["capabilities"].is_object()
                || !params["clientInfo"]["name"].is_string()
                || !params["clientInfo"]["version"].is_string()
            {
                return bad_params();
            }
            json!({"protocolVersion":"2025-11-25","capabilities":{"tools":{}},
                   "serverInfo":{"name":env!("CARGO_PKG_NAME"),"version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => tools(),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return bad_params();
            };
            if !matches!(
                name,
                "scene.inspect"
                    | "scene.dependencies"
                    | "scene.helperPreview"
                    | "scene.apply"
                    | "render.preview"
            ) {
                return Some(error(id, -32602, msg::unknown_tool()));
            }
            let empty = Map::new();
            let args = match params.get("arguments") {
                Some(Value::Object(args)) => args,
                None => &empty,
                _ => return bad_params(),
            };
            let (is_error, text) = match call(session, name, args) {
                Ok(text) => (false, text),
                Err(message) => (true, message),
            };
            json!({"content":[{"type":"text","text":text}],"isError":is_error})
        }
        _ => return Some(error(id, -32601, msg::unknown_method())),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
