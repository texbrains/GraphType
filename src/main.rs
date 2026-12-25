mod mcp;
mod session;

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
    let mut session = Session::default();
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(request) if protocol => mcp::respond(&mut session, request),
            Ok(request) => Some(
                session
                    .request(request)
                    .unwrap_or_else(|error| json!({"ok":false,"error":error})),
            ),
            Err(_) if protocol => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
            Err(error) => Some(json!({"ok":false,"error":error.to_string()})),
        };
        if let Some(value) = response {
            serde_json::to_writer(&mut out, &value)?;
            out.write_all(b"\n")?;
            out.flush()?;
        }
    }
    Ok(())
}
