//! MCP stdio, 2025-11-25 handshake. The session owns all edits and transactions.

use crate::session::Session;
use graphtype::messages as msg;
use serde_json::{json, Map, Value};

fn tools() -> Value {
    let empty = json!({"type":"object", "additionalProperties":false});
    let edit = |op: &str, fields: &[&str]| {
        let mut properties = json!({"op":{"const":op}});
        let mut required = vec!["op"];
        for &field in fields {
            properties[field] = match field {
                "x" | "y" => json!({"type":"number"}),
                "visible" | "locked" => json!({"type":"boolean"}),
                "cascade" => json!({"type":"boolean","default":false}),
                "names" => {
                    json!({"type":"array","minItems":1,"items":{"type":"string","minLength":1},"uniqueItems":true})
                }
                "mode" => {
                    json!({"enum":["left","hcenter","right","top","vcenter","bottom","distribute_horizontal","distribute_vertical","distribute_horizontal_gaps","distribute_vertical_gaps"]})
                }
                "delta" => {
                    json!({"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2})
                }
                "publication" => json!({"type":["object","null"],"additionalProperties":false,
                    "properties":{"mmPerWorldUnit":{"type":"number","minimum":1e-9,"maximum":1e9},
                        "modelUnit":{"type":"string","minLength":1,"maxLength":64}}}),
                "offset" => json!({"type":["array","null"],"items":{"type":"number"},
                    "minItems":2,"maxItems":2}),
                _ => json!({"type":"string"}),
            };
            if field != "cascade" {
                required.push(field);
            }
        }
        json!({"type":"object", "properties":properties, "additionalProperties":false,
               "required":required})
    };
    let style = json!({"type":"object","additionalProperties":false,"minProperties":3,
    "required":["op","name"],"properties":{
        "op":{"const":"style"},"name":{"type":"string"},
        "color":{"type":"string","pattern":"^#[a-fA-F0-9]{6}$"},
        "fill":{"type":"string","pattern":"^(none|#[a-fA-F0-9]{6})$"},
        "width":{"type":"number","minimum":0.25,"maximum":24},
        "dash":{"enum":["solid","dashed","dotted","dashdot"]},
        "opacity":{"type":"number","minimum":0,"maximum":1},
        "strokeOpacity":{"type":"number","minimum":0,"maximum":1},
        "fillOpacity":{"type":"number","minimum":0,"maximum":1},
        "arrow":{"enum":["end","start","both","none","open"]},
        "fontSize":{"type":"number","minimum":1,"maximum":512},
        "pointRadius":{"type":"number","minimum":0.75,"maximum":24},
        "precision":{"type":"integer","minimum":0,"maximum":9},
        "unit":{"enum":["none","mm","cm","m","km","in","ft","deg","rad"]}
    }});
    json!({"tools":[
        {"name":"scene.inspect", "description":msg::inspect(),"inputSchema":empty},
        {"name":"scene.dependencies","description":msg::dependencies(),
         "inputSchema":{"type":"object","additionalProperties":false,
            "required":["name"],"properties":{"name":{"type":"string","minLength":1}}}},
        {"name":"scene.apply", "description":msg::apply(),
         "inputSchema":{"type":"object","additionalProperties":false,
            "required":["revision","preview","edits"],
            "properties":{
                "revision":{"type":"integer","minimum":0},
                "preview":{"type":"boolean"},
                "edits":{"type":"array","minItems":1,"items":{"oneOf":[
                    edit("apply",&["source"]), edit("append",&["source"]), edit("fit",&[]), edit("publicationScale",&["publication"]),
                    edit("move",&["name","x","y"]),
                    edit("label",&["name","offset"]),
                    edit("rename",&["name","to"]), style, edit("resetstyle",&["name"]),
                    edit("visibility",&["name","visible"]), edit("pointlabel",&["name","visible"]),
                    edit("lock",&["name","locked"]), edit("delete",&["name","cascade"]),
                    edit("arrange",&["names","mode"]), edit("translate",&["names","delta"]), edit("deleteMany",&["names","cascade"])
                ]}}
            }
        }},
        {"name":"render.preview","description":msg::preview(),"inputSchema":empty}
    ]})
}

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
                "scene.inspect" | "scene.dependencies" | "scene.apply" | "render.preview"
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
