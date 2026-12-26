use serde_json::{json, Value};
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

    fn finish(mut self) {
        drop(self.child.stdin.take());
        assert!(self.replies.next().is_none());
        assert!(self.child.wait().unwrap().success());
    }
}

const SOURCE: &str = "# 线段与中点\nP_1=(0,0)\nP_2=(4,0)\nM=midpoint(P_1,P_2)\ns=segment(P_1,P_2)";

#[test]
fn session_recovers_from_bad_input_and_keeps_drag_previews_temporary() {
    let mut app = Client::start("--session", None);
    assert_eq!(app.request("{")["ok"], false);
    let original = app.request(json!({"op":"apply","source":SOURCE}));
    assert_eq!(original["source"], SOURCE);
    let points = original["points"].as_array().unwrap();
    assert_eq!(points.len(), 3);
    assert_eq!(points[0]["free"], true);
    assert_eq!(points[1]["free"], true);
    assert_eq!(points[2]["name"], "M");
    assert_eq!(points[2]["free"], false);
    let preview = app.request(json!({"op":"move","name":"P_2","x":3,"y":2,"preview":true}));
    assert_eq!(preview["revision"], original["revision"]);
    assert_eq!(preview["points"][0], original["points"][0]);
    assert_eq!(preview["points"][1]["y"], 2.0);
    assert_eq!(preview["points"][2]["x"], 1.5);
    assert_eq!(preview["points"][2]["y"], 1.0);
    assert_ne!(preview["svg"], original["svg"]);
    let invalid = app.request(json!({"op":"move","name":"M","x":0,"y":1}));
    assert_eq!(invalid["ok"], false);
    let current = app.request(json!({"op":"inspect"}));
    assert_eq!(current["document"], original["document"]);
    assert_eq!(current["revision"], original["revision"]);
    app.finish();
}

#[test]
fn mcp_negotiates_tools_and_renders_only_the_accepted_revision() {
    let mut app = Client::start("--mcp", None);
    let init = app.request(json!({
        "jsonrpc":"2.0", "id":1, "method":"initialize",
        "params":{"protocolVersion":"2025-11-25","capabilities":{},
                  "clientInfo":{"name":"test","version":"1"}}
    }));
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
    assert!(init["result"]["capabilities"]["tools"].is_object());
    app.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let list = app.request(json!({"jsonrpc":"2.0","method":"tools/list","id":"list"}));
    assert_eq!(list["id"], "list");
    let tools = list["result"]["tools"].as_array().unwrap();
    for name in ["scene.inspect", "scene.apply", "render.preview"] {
        assert!(tools.iter().any(|tool| tool["name"] == name));
    }

    let mut call = |id: u32, name: &str, args: Value| {
        let reply = app.request(json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":name,"arguments":args}}));
        assert_eq!(reply["id"], id);
        reply["result"].clone()
    };
    let inspect = call(2, "scene.inspect", json!({}));
    let state: Value =
        serde_json::from_str(inspect["content"][0]["text"].as_str().unwrap()).unwrap();
    let apply = |source, preview| {
        json!({"revision":state["revision"],"preview":preview,
               "edits":[{"op":"apply","source":source}]})
    };
    let draft = call(3, "scene.apply", apply("Q=(0,1)", true));
    assert_eq!(draft["isError"], false);
    let commit = call(4, "scene.apply", apply(SOURCE, false));
    assert_eq!(commit["isError"], false);
    let stale = call(5, "scene.apply", apply("Q=(0,1)", false));
    assert_eq!(stale["isError"], true);
    let rendered = call(6, "render.preview", json!({}));
    let svg = rendered["content"][0]["text"].as_str().unwrap();
    assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
    assert!(svg.contains("<line ") && svg.contains("<path "));
    let glyphs: Vec<_> = svg.split("xlink:href=\"#").skip(1).collect();
    assert!(glyphs.len() >= 5, "expected glyphs for P_1, P_2 and M");
    for glyph in glyphs {
        let id = glyph.split_once('"').unwrap().0;
        assert_eq!(svg.matches(&format!("id=\"{id}\"")).count(), 1);
    }
    app.finish();
}

#[test]
fn session_localizes_diagnostics_without_changing_the_drawing() {
    let mut english = Client::start("--session", None);
    let mut chinese = Client::start("--session", Some("zh_CN"));
    let invalid = json!({"op":"apply","source":"A=(1,2)\ns=segment(A,B)"});
    assert_eq!(
        english.request(&invalid)["error"],
        "Line 2: Undefined name “B”."
    );
    assert_eq!(chinese.request(&invalid)["error"], "第 2 行：未定义“B”");
    let source = json!({"op":"apply","source":"# 线段\nA=(0,0)\ns=segment(A,A)"});
    let en = english.request(&source);
    let zh = chinese.request(&source);
    assert_eq!(en["warnings"], json!(["s: The two points coincide."]));
    assert_eq!(zh["warnings"], json!(["s：两点重合"]));
    assert_eq!(en["document"], zh["document"]);
    assert_eq!(en["svg"], zh["svg"]);
    english.finish();
    chinese.finish();
}

#[test]
fn mcp_localizes_descriptions_and_preserves_tool_identifiers() {
    for (locale, expected) in [
        (None, "Read the SVG source of the current drawing."),
        (Some("zh_CN"), "读取当前图稿的 SVG 源码。"),
    ] {
        let mut client = Client::start("--mcp", locale);
        let list = client.request(json!({"jsonrpc":"2.0","method":"tools/list","id":1}));
        let preview = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == "render.preview")
            .unwrap();
        assert_eq!(preview["description"], expected);
        client.finish();
    }
}
