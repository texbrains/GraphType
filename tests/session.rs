//! End-to-end process tests grouped by feature; shared client uses the actual engine executable.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fmt::Display;
use std::io::{BufRead, BufReader, Lines, Write};
use std::process::{Child, ChildStdout, Command, Stdio};

struct Client {
    child: Child,
    replies: Lines<BufReader<ChildStdout>>,
}

impl Client {
    fn start(mode: &str, language: Option<&str>) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_graphtype"));
        match language {
            Some(locale) => command.env("GRAPHTYPE_LANGUAGE", locale),
            None => command.env_remove("GRAPHTYPE_LANGUAGE"),
        };
        let mut child = command
            .arg(mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let replies = BufReader::new(child.stdout.take().unwrap()).lines();
        Self { child, replies }
    }

    fn send(&mut self, line: impl Display) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    fn request(&mut self, line: impl Display) -> Value {
        self.send(line);
        serde_json::from_str(&self.replies.next().expect("missing reply").unwrap()).unwrap()
    }

    fn tool(&mut self, id: u32, name: &str, args: Value) -> Value {
        let reply = self.request(json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":name,"arguments":args}}));
        assert_eq!(reply["id"], id);
        reply["result"].clone()
    }

    fn export(&mut self) -> String {
        let output = self.request(json!({"op":"export"}));
        assert_eq!(output["ok"], true);
        let svg = output["svg"].as_str().unwrap();
        assert!(svg.starts_with("<svg ") && svg.contains("<path ") && svg.ends_with("</svg>"));
        svg.into()
    }

    fn finish(mut self) {
        drop(self.child.stdin.take());
        assert!(self.replies.next().is_none());
        assert!(self.child.wait().unwrap().success());
    }
}

const SOURCE: &str = "# 线段与中点\nP_1=(0,0)\nP_2=(4,0)\nM=midpoint(P_1,P_2)\ns=segment(P_1,P_2)";

fn points(frame: &Value) -> BTreeMap<&str, &Value> {
    frame["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["layer"] == 2)
        .map(|item| &item["point"])
        .map(|p| (p["name"].as_str().unwrap(), p))
        .collect()
}

fn merge(parts: &mut BTreeMap<u64, Value>, frame: &Value) {
    for key in frame["remove"].as_array().unwrap() {
        assert!(parts.remove(&key.as_u64().unwrap()).is_some());
    }
    for item in frame["upsert"].as_array().unwrap() {
        let mut item = item.clone();
        let key = item["key"].as_u64().unwrap();
        if item.get("body").is_none() {
            item["body"] = parts[&key]["body"].clone();
        }
        parts.insert(key, item);
    }
}

#[path = "session/desktop.rs"]
mod desktop;
#[path = "session/editing.rs"]
mod editing;
#[path = "session/geometry_numeric.rs"]
mod geometry_numeric;
#[path = "session/mcp.rs"]
mod mcp;
#[path = "session/numerical.rs"]
mod numerical;
#[path = "session/parametric.rs"]
mod parametric;
#[path = "session/publication.rs"]
mod publication;

#[path = "session/paths.rs"]
mod paths;

#[path = "session/regions.rs"]
mod regions;

#[path = "session/curve_operations.rs"]
mod curve_operations;
