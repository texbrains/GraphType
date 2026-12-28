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

#[test]
fn examples_start_clean_and_label_edits_use_the_same_transaction_as_geometry() {
    let mut app = Client::start("--session", None);
    for source in [
        include_str!("../examples/triangle.txt"),
        include_str!("../examples/circles.txt"),
        include_str!("../examples/midline.txt"),
        include_str!("../examples/similar.txt"),
        include_str!("../examples/inscribed.txt"),
        include_str!("../examples/incline.txt"),
    ] {
        let result = app.request(json!({"op":"new","source":source}));
        assert_eq!(result["document"]["source"], source);
        assert_eq!(result["canUndo"], false);
        assert_eq!(result["warnings"], json!([]));
    }
    let original = app.export();
    assert_eq!(original.matches("<line ").count(), 3);
    let preview = app.request(json!({"op":"label","name":"n","offset":[42,-17],"preview":true}));
    let label = preview["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["label"]["name"] == "n")
        .unwrap();
    assert!(label["label"]["anchor"].is_array());
    assert!(label.get("body").is_none());
    assert_eq!(app.export(), original);
    let commit = app.request(json!({"op":"label","name":"n","offset":[42,-17]}));
    assert!(commit.get("textEdit").is_none());
    assert_ne!(app.export(), original);
    let snapshot = app.request(json!({"op":"inspect"}));
    assert_eq!(
        snapshot["document"]["objects"]["n"]["offset"],
        json!([42., -17.])
    );
    for bad in [
        json!({"op":"new","source":"bad"}),
        json!({"op":"label","name":"n"}),
        json!({"op":"label","name":"n","offset":[1e8,1]}),
        json!({"op":"label","name":"normal","offset":[0,0]}),
    ] {
        assert_eq!(app.request(bad)["ok"], false);
    }
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        snapshot["document"]
    );
    assert_eq!(app.request(json!({"op":"undo"}))["canUndo"], false);
    assert_eq!(app.export(), original);
    app.finish();
}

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

#[test]
fn session_recovers_from_bad_input_and_keeps_drag_previews_temporary() {
    let mut app = Client::start("--session", None);
    assert_eq!(app.request("{")["ok"], false);
    let original = app.request(json!({"op":"apply","source":SOURCE}));
    assert_eq!(original["reset"], true);
    assert_eq!(original["base"], 0);
    assert_eq!(original["document"]["source"], SOURCE);
    let handles = points(&original);
    assert_eq!(handles.len(), 3);
    assert_eq!(handles["P_1"]["free"], true);
    assert_eq!(handles["P_2"]["free"], true);
    assert_eq!(handles["M"]["free"], false);
    let svg = app.export();
    let first_serial = original["serial"].as_u64().unwrap();
    for (base, x) in (first_serial..).zip([3, 2]) {
        let preview = app.request(json!({"op":"move","name":"P_2","x":x,"y":2,"preview":true}));
        assert_eq!(preview["revision"], original["revision"]);
        assert_eq!(preview["base"], base);
        assert_eq!(preview["reset"], false);
        for field in [
            "document",
            "objects",
            "measurements",
            "warnings",
            "textEdit",
        ] {
            assert!(
                preview.get(field).is_none(),
                "unexpected {field} in preview"
            );
        }
        let moved = points(&preview);
        assert!(!moved.contains_key("P_1"));
        assert_eq!(moved["P_2"]["y"], 2.0);
        assert_eq!(moved["M"]["x"], f64::from(x) / 2.);
        assert_eq!(moved["M"]["y"], 1.0);
        assert_eq!(preview["serial"], base + 1);
        assert_eq!(app.export(), svg);
    }
    let invalid = app.request(json!({"op":"move","name":"M","x":0,"y":1}));
    assert_eq!(invalid["ok"], false);
    let current = app.request(json!({"op":"inspect"}));
    assert_eq!(current["reset"], true);
    assert_eq!(current["document"], original["document"]);
    assert_eq!(current["revision"], original["revision"]);
    assert_eq!(current["upsert"], original["upsert"]);
    app.finish();
}

#[test]
fn inspector_tracks_declaration_lines_and_ordered_inputs_independently_of_geometry() {
    let mut app = Client::start("--session", None);
    let source = "s=segment(B,A)\nA=(0,0)\nB=(3,4)\nM=midpoint(A,B)\nc=circle(M,B)";
    let initial = app.request(json!({"op":"apply","source":source}));
    let rows = &initial["objects"];
    let (a, b) = (&rows[1]["id"], &rows[2]["id"]);
    assert_eq!(rows[0]["line"], 1);
    assert_eq!(rows[0]["inputs"], json!([b, a]));
    assert_eq!(rows[0]["measure"], 5.0);
    assert_eq!(rows[1]["inputs"], json!([]));
    assert_eq!(rows[3]["measure"], json!([1.5, 2.0]));
    assert_eq!(rows[4]["measure"], 2.5);

    let source = format!("# 线段\n\n{source}");
    let shifted = app.request(json!({"op":"apply","source":source}));
    assert_eq!(shifted["objects"][0]["line"], 3);
    assert_eq!(shifted["objects"][4]["line"], 7);
    let reversed = app.request(json!({"op":"apply","source":source.replace("B,A", "A,B")}));
    assert_eq!(reversed["objects"][0]["id"], rows[0]["id"]);
    assert_eq!(reversed["objects"][0]["inputs"], json!([a, b]));
    app.finish();
}

#[test]
fn inspector_commits_only_changed_values_including_undefined_and_restored_radii() {
    let mut app = Client::start("--session", None);
    let source = "A=(0,0)\nB=(4,0)\nC=(0,3)\nt=triangle(A,C,B)\ni=incircle(A,B,C)\no=circumcircle(A,B,C)\ns=segment(A,C)";
    let initial = app.request(json!({"op":"apply","source":source}));
    let rows = &initial["objects"];
    assert_eq!(rows[3]["measure"], 6.0);
    let inner = rows[4]["measure"].as_f64().unwrap();
    let outer = rows[5]["measure"].as_f64().unwrap();
    assert!((inner - 1.0).abs() < 1e-14 && (outer - 2.5).abs() < 1e-14);
    let key = |i: usize| rows[i]["id"].to_string();

    // AC rotates without changing length. The circles become undefined.
    let mut drag = json!({"op":"move","name":"C","x":3,"y":0,"preview":true});
    assert!(app.request(&drag).get("measurements").is_none());
    drag["preview"] = false.into();
    let commit = app.request(&drag);
    assert_eq!(
        commit["measurements"],
        json!({(key(2)): [3.0, 0.0], (key(3)): 0.0, (key(4)): null, (key(5)): null})
    );
    let undo = app.request(json!({"op":"undo"}));
    assert_eq!(
        undo["measurements"],
        json!({(key(2)): [0.0, 3.0], (key(3)): 6.0, (key(4)): inner, (key(5)): outer})
    );
    app.finish();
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

#[test]
fn desktop_patches_reproduce_snapshots_and_use_utf16_text_positions() {
    let mut app = Client::start("--session", None);
    let source = format!("# 📐\n{SOURCE}");
    let offset = source.split_once("4,0").unwrap().0.encode_utf16().count();
    let original = app.request(json!({"op":"apply","source":source}));
    let mut parts = BTreeMap::new();
    merge(&mut parts, &original);
    let initial = parts.clone();
    let moved = app.request(json!({"op":"move","name":"P_2","x":3,"y":2}));
    assert_eq!(moved["base"], original["serial"]);
    assert_eq!(moved["textEdit"], json!([offset, 3, "3,2"]));
    assert!(moved["frame"].is_object() && moved.get("objects").is_none());
    assert_eq!(moved["warnings"], json!([]));
    assert!(moved["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["layer"] == 3 && item.get("body").is_none()));
    merge(&mut parts, &moved);
    assert_ne!(parts, initial);
    let snapshot = app.request(json!({"op":"inspect"}));
    let mut complete = BTreeMap::new();
    merge(&mut complete, &snapshot);
    assert_eq!(parts, complete);

    let undo = app.request(json!({"op":"undo"}));
    assert_eq!(undo["base"], snapshot["serial"]);
    assert_eq!(undo["textEdit"], json!([offset, 3, "4,0"]));
    assert_eq!(undo.get("frame"), Some(&Value::Null));
    merge(&mut parts, &undo);
    assert_eq!(parts, initial);
    let reduced = app.request(json!({"op":"apply","source":"P_1=(0,0)\nP_2=(4,0)"}));
    assert_eq!(reduced["objects"].as_array().unwrap().len(), 2);
    merge(&mut parts, &reduced);
    complete.clear();
    merge(&mut complete, &app.request(json!({"op":"inspect"})));
    assert_eq!(parts, complete);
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
    let current: Value =
        serde_json::from_str(commit["content"][0]["text"].as_str().unwrap()).unwrap();
    let label = call(
        7,
        "scene.apply",
        json!({"revision":current["revision"],"preview":false,
        "edits":[{"op":"label","name":"M","offset":[20,-35]}]}),
    );
    assert_eq!(label["isError"], false);
    let updated: Value =
        serde_json::from_str(label["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(updated["source"], SOURCE);
    assert_eq!(updated["objects"][2]["offset"], json!([20., -35.]));
    assert_ne!(
        call(8, "render.preview", json!({}))["content"][0]["text"],
        svg
    );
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
    assert_eq!(english.export(), chinese.export());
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
