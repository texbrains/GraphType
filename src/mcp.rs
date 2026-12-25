//! MCP stdio, 2025-11-25 handshake. The session owns all edits and transactions.

use crate::session::Session;
use serde_json::{json, Map, Value};

fn tools() -> Value {
    let empty = json!({"type":"object", "additionalProperties":false});
    let edit = |op: &str, fields: &[&str]| {
        let mut properties = json!({"op":{"const":op}});
        for &field in fields {
            let ty = if matches!(field, "x" | "y") {
                "number"
            } else {
                "string"
            };
            properties[field] = json!({"type":ty});
        }
        let required = [&["op"][..], fields].concat();
        json!({"type":"object", "properties":properties, "additionalProperties":false,
               "required":required})
    };
    json!({"tools":[
        {"name":"scene.inspect", "description":"读取当前图稿的源码、版本、对象和诊断。","inputSchema":empty},
        {"name":"scene.apply", "description":"按当前修订号整批改图。preview 为 true 时只试算。apply 替换全文，append 追加声明，fit 适配画布。每行一个声明，如 A=(0,0)、B=(4,0)、M=midpoint(A,B)、s=segment(A,B)、c=circle(M,A)。triangle、incircle、circumcircle 接受三个点名。颜色用 #RRGGBB。",
         "inputSchema":{"type":"object","additionalProperties":false,
            "required":["revision","preview","edits"],
            "properties":{
                "revision":{"type":"integer","minimum":0},
                "preview":{"type":"boolean"},
                "edits":{"type":"array","minItems":1,"items":{"oneOf":[
                    edit("apply",&["source"]), edit("append",&["source"]), edit("fit",&[]),
                    edit("move",&["name","x","y"]),
                    edit("rename",&["name","to"]), edit("style",&["name","color"])
                ]}}
            }
        }},
        {"name":"render.preview","description":"读取当前图稿的 SVG 源码。","inputSchema":empty}
    ]})
}

fn call(session: &mut Session, name: &str, args: &Map<String, Value>) -> Result<String, String> {
    let request = if name == "scene.apply" {
        if args.len() != 3
            || !args.get("revision").is_some_and(Value::is_u64)
            || !args.get("preview").is_some_and(Value::is_boolean)
            || args
                .get("edits")
                .and_then(Value::as_array)
                .is_none_or(Vec::is_empty)
        {
            return Err("需要非负整数 revision、布尔值 preview 和非空数组 edits".into());
        }
        json!({"op":"batch","revision":args["revision"],"preview":args["preview"],"edits":args["edits"]})
    } else {
        if !args.is_empty() {
            return Err(format!("{name} 不接受参数"));
        }
        json!({"op":"inspect"})
    };
    let mut result = session.request(request)?;
    let fields = result.as_object_mut().expect("session returns an object");
    let svg = fields.remove("svg");
    if name == "render.preview" {
        return match svg {
            Some(Value::String(text)) => Ok(text),
            _ => Err("图稿未生成 SVG".into()),
        };
    }
    fields.remove("document");
    Ok(result.to_string())
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

pub fn respond(session: &mut Session, message: Value) -> Option<Value> {
    let invalid = || Some(error(&Value::Null, -32600, "Invalid Request"));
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
    let bad_params = || Some(error(id, -32602, "Invalid params"));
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
            if !matches!(name, "scene.inspect" | "scene.apply" | "render.preview") {
                return Some(error(id, -32602, "Unknown tool"));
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
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
