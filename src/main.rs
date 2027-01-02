mod mcp;
mod session;

use graphtype::{messages as msg, profile};
use serde_json::{json, Value};
use session::Session;
use std::io::{self, BufRead, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protocol = match std::env::args().nth(1).as_deref() {
        Some("--session") => false,
        Some("--mcp") => true,
        _ => {
            eprintln!("graphtype --session | --mcp");
            std::process::exit(2);
        }
    };
    msg::init_from_env();
    let mut session = Session::default();
    let mut out = io::stdout().lock();
    let profiling =
        !protocol && std::env::var_os("GRAPHTYPE_PROFILE_DIR").is_some_and(|p| !p.is_empty());
    let mut trace = if profiling {
        profile::Writer::open()
    } else {
        None
    };
    let mut request_number = 0_u64;
    for line in io::stdin().lock().lines() {
        let line = line?;
        request_number += 1;
        let parse_start = trace.as_ref().map(|_| std::time::Instant::now());
        let mut parsed = serde_json::from_str::<Value>(&line);
        let mut key = Value::Null;
        let mut op = String::new();
        let mut preview = false;
        if profiling {
            if let Ok(request) = &mut parsed {
                op = request["op"].as_str().unwrap_or("").to_owned();
                preview = request["preview"].as_bool().unwrap_or(false);
                if let Some(object) = request.as_object_mut() {
                    key = object.remove("_profile").unwrap_or(Value::Null);
                }
            }
            if key.is_null() {
                key = json!({"request": request_number});
            }
        }
        if let Some(start) = parse_start {
            profile::begin();
            profile::record("rust_request_parse", start.elapsed().as_nanos() as u64);
        }
        let compute = profile::span("rust_session");
        let response = match parsed {
            Ok(request) if protocol => mcp::respond(&mut session, request),
            Ok(request) => Some(session.request(request).unwrap_or_else(|error| {
                let mut result = json!({"ok":false,"error":error});
                if let Some(line) = msg::error_line(&error) {
                    result["errorLine"] = line.into();
                }
                result
            })),
            Err(_) if protocol => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":msg::parse_error()}}),
            ),
            Err(error) => Some(json!({"ok":false,"error":msg::decode(error)})),
        };
        drop(compute);
        if let Some(value) = response {
            let encode = profile::span("rust_response_encode_write");
            serde_json::to_writer(&mut out, &value)?;
            drop(encode);
            let flush = profile::span("rust_response_flush");
            out.write_all(b"\n")?;
            out.flush()?;
            drop(flush);
            if let Some(writer) = &mut trace {
                writer.finish(key, &op, preview, value["serial"].clone());
            }
        } else if let Some(writer) = &mut trace {
            writer.finish(key, &op, preview, Value::Null);
        }
    }
    Ok(())
}
