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

#[test]
fn examples_start_clean_and_label_edits_use_the_same_transaction_as_geometry() {
    let mut app = Client::start("--session", None);
    for source in [
        include_str!("../examples/triangle.txt"),
        include_str!("../examples/circles.txt"),
        include_str!("../examples/midline.txt"),
        include_str!("../examples/similar.txt"),
        include_str!("../examples/inscribed.txt"),
        include_str!("../examples/orthocenter.txt"),
        include_str!("../examples/tangents.txt"),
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
    for name in [
        "scene.inspect",
        "scene.dependencies",
        "scene.apply",
        "render.preview",
    ] {
        assert!(tools.iter().any(|tool| tool["name"] == name));
    }

    let inspect = app.tool(2, "scene.inspect", json!({}));
    let state: Value =
        serde_json::from_str(inspect["content"][0]["text"].as_str().unwrap()).unwrap();
    let apply = |source, preview| {
        json!({"revision":state["revision"],"preview":preview,
               "edits":[{"op":"apply","source":source}]})
    };
    let draft = app.tool(3, "scene.apply", apply("Q=(0,1)", true));
    assert_eq!(draft["isError"], false);
    let commit = app.tool(4, "scene.apply", apply(SOURCE, false));
    assert_eq!(commit["isError"], false);
    let stale = app.tool(5, "scene.apply", apply("Q=(0,1)", false));
    assert_eq!(stale["isError"], true);
    let rendered = app.tool(6, "render.preview", json!({}));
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
    let label = app.tool(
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
        app.tool(8, "render.preview", json!({}))["content"][0]["text"],
        svg
    );
    app.finish();
}

#[test]
fn mcp_checks_dependencies_before_cascading_a_delete() {
    let mut app = Client::start("--mcp", None);
    let mut ids = 1..;
    let mut call = |name: &str, args: Value| -> Result<Value, String> {
        let reply = app.tool(ids.next().unwrap(), name, args);
        let text = reply["content"][0]["text"].as_str().unwrap();
        if reply["isError"] == true {
            return Err(text.to_owned());
        }
        Ok(serde_json::from_str(text).unwrap())
    };
    let scene = call(
        "scene.apply",
        json!({"revision":0,"preview":false,"edits":[
            {"op":"apply","source":"A=(1,2)\nB=(5,0)\nM=midpoint(A,B)\ns=segment(M,B)"},
            {"op":"visibility","name":"A","visible":false},
            {"op":"pointlabel","name":"M","visible":false},
            {"op":"lock","name":"s","locked":true}
        ]}),
    )
    .unwrap();
    let objects = &scene["objects"];
    assert_eq!(objects[0]["hidden"], true);
    assert_eq!(objects[2]["labelHidden"], true);
    assert_eq!(objects[3]["locked"], true);
    assert_eq!(
        objects[3]["inputs"],
        json!([objects[2]["id"], objects[1]["id"]])
    );
    for bad in [
        json!({}),
        json!({"name":5}),
        json!({"name":"A","extra":true}),
        json!({"name":"missing"}),
    ] {
        assert!(call("scene.dependencies", bad).is_err());
    }
    let check = call("scene.dependencies", json!({"name":"A"})).unwrap();
    assert_eq!(check["revision"], scene["revision"]);
    assert_eq!(check["dependents"], json!(["M", "s"]));
    assert_eq!(check["locked"], json!(["s"]));
    let batch =
        |preview, edits| json!({"revision":check["revision"],"preview":preview,"edits":edits});
    for edit in [
        json!({"op":"delete","name":"A"}),
        json!({"op":"delete","name":"A","cascade":true}),
        json!({"op":"visibility","name":"B","visible":"false"}),
        json!({"op":"pointlabel","name":"A"}),
        json!({"op":"lock","name":"s","locked":0}),
    ] {
        assert!(call("scene.apply", batch(false, json!([edit]))).is_err());
    }
    let edits = json!([
        {"op":"lock","name":"s","locked":false},
        {"op":"delete","name":"A","cascade":true}
    ]);
    let preview = call("scene.apply", batch(true, edits.clone())).unwrap();
    assert_eq!(preview["source"], "B=(5,0)\n");
    assert_eq!(call("scene.inspect", json!({})).unwrap(), scene);
    let done = call("scene.apply", batch(false, edits)).unwrap();
    assert_eq!(done["objects"], json!([objects[1]]));
    assert_eq!(done["revision"], 2);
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
        let tools = list["result"]["tools"].as_array().unwrap();
        let tool = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap();
        assert_eq!(tool("render.preview")["description"], expected);
        let dependencies = tool("scene.dependencies");
        assert_eq!(dependencies["inputSchema"]["required"], json!(["name"]));
        let description = dependencies["description"].as_str().unwrap();
        assert!(description.contains(if locale.is_some() { "锁定" } else { "locked" }));
        let variants = tool("scene.apply")["inputSchema"]["properties"]["edits"]["items"]["oneOf"]
            .as_array()
            .unwrap();
        for (op, field) in [
            ("visibility", "visible"),
            ("pointlabel", "visible"),
            ("lock", "locked"),
            ("delete", "cascade"),
        ] {
            let variant = variants
                .iter()
                .find(|v| v["properties"]["op"]["const"] == op)
                .unwrap();
            assert_eq!(variant["properties"][field]["type"], "boolean");
            if op == "delete" {
                assert_eq!(variant["properties"]["cascade"]["default"], false);
                assert_eq!(variant["required"], json!(["op", "name"]));
            } else {
                assert_eq!(variant["required"], json!(["op", "name", field]));
            }
        }
        client.finish();
    }
}

#[test]
fn hidden_and_locked_state_follow_document_history_and_desktop_deltas() {
    let mut app = Client::start("--session", None);
    let full = app.request(json!({"op":"new","source":SOURCE}));
    assert_eq!(full["hiddenPoints"], json!([]));
    let id = &full["document"]["objects"]["P_1"]["id"];
    app.request(json!({"op":"label","name":"P_1","offset":[35,-29]}));
    let manual = app.export();
    let locked = app.request(json!({"op":"lock","name":"P_1","locked":true}));
    assert_eq!(locked["itemUpdates"].as_object().unwrap().len(), 1);
    assert_eq!(locked["itemUpdates"]["P_1"]["locked"], true);
    let patch = locked["upsert"].as_array().unwrap();
    assert_eq!(patch.len(), 2);
    assert!(patch
        .iter()
        .all(|node| &node["id"] == id && node["locked"] == true && node.get("body").is_none()));
    assert_eq!(manual, app.export());
    let names = app.request(json!({"op":"pointlabel","name":"P_1","visible":false}));
    assert_eq!(names["remove"].as_array().unwrap().len(), 1);
    let hidden = app.request(json!({"op":"visibility","name":"P_1","visible":false}));
    assert_eq!(hidden["hiddenPoints"][0]["locked"], true);
    assert_eq!(hidden["hiddenPoints"][0]["name"], "P_1");
    let check = app.request(json!({"op":"dependencies","name":"P_1"}));
    assert_eq!(check["revision"], hidden["revision"]);
    assert_eq!(check["dependents"], json!(["M", "s"]));
    let reset = app.request(json!({"op":"inspect"}));
    assert_eq!(
        reset["serial"].as_u64().unwrap(),
        hidden["serial"].as_u64().unwrap() + 1
    );
    assert_eq!(reset["hiddenPoints"], hidden["hiddenPoints"]);
    assert!(reset["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .all(|part| &part["id"] != id));
    let saved = &reset["document"]["objects"]["P_1"];
    for key in ["hidden", "labelHidden", "locked"] {
        assert_eq!(saved[key], true);
    }
    assert_eq!(saved["offset"], json!([35., -29.]));
    let show = app.request(json!({"op":"undo"}));
    assert_eq!(show["hiddenPoints"], json!([]));
    assert!(points(&show).contains_key("P_1"));
    assert_ne!(manual, app.export());
    app.request(json!({"op":"undo"}));
    assert_eq!(manual, app.export());
    app.finish();
}

#[test]
fn binary_exports_follow_commits_not_drag_previews() {
    use base64::{engine::general_purpose::STANDARD, Engine};

    let export = |app: &mut Client| {
        ["pdf", "emf"].map(|format| {
            let reply = app.request(json!({"op":"export","format":format}));
            assert_eq!(reply["ok"], true, "{format}: {}", reply["error"]);
            STANDARD.decode(reply["base64"].as_str().unwrap()).unwrap()
        })
    };
    let mut app = Client::start("--session", None);
    let initial = app.request(json!({"op":"apply","source":SOURCE}));
    assert_eq!(initial["ok"], true);
    let original = export(&mut app);
    assert!(original[0].starts_with(b"%PDF-"));
    assert_eq!(&original[1][40..44], b" EMF");

    let mut drag = json!({"op":"move","name":"P_2","x":3,"y":2,"preview":true});
    let preview = app.request(&drag);
    assert_eq!(points(&preview)["P_2"]["y"], 2.0);
    assert!(export(&mut app) == original);
    drag["preview"] = false.into();
    let commit = app.request(&drag);
    assert_eq!(commit["base"], preview["serial"]);
    let updated = export(&mut app);
    assert!(updated[0] != original[0] && updated[1] != original[1]);
    app.finish();
}

#[test]
fn label_paths_and_publication_share_positions_and_reject_partial_output() {
    let mut app = Client::start("--session", None);
    let source = "A=(0,0)\nT=text(A,\"Time < 2 & $x$\\nTime\",180,left,-90)\nS=formula(A,\"\\\\textcolor{LightSkyBlue}{A}\")";
    let applied = app.request(json!({"op":"apply","source":source}));
    assert_eq!(applied["ok"], true, "{applied}");
    let paths = applied["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["body"]["paths"].as_array())
        .flatten()
        .collect::<Vec<_>>();
    assert!(paths.iter().all(|p| p["d"][0].as_f64() == Some(0.)));
    assert!(paths.iter().any(|p| p["fill"] == "#87cefa"));
    let fixed = app.export();
    assert!(fixed.contains("rotate(-90)") && !fixed.contains("<text "));
    let editable = app.request(json!({"op":"export","format":"svg-text"}));
    assert!(editable["svg"]
        .as_str()
        .unwrap()
        .contains("Time &lt; 2 &amp; "));
    let tikz = app.request(json!({"op":"export","format":"tikz"}));
    let tex = tikz["tikz"].as_str().unwrap();
    assert!(tex.contains(r"\begin{tikzpicture}"));
    assert!(tex.contains(r"\textcolor[HTML]{87CEFA}{A}"));
    for latex in [r"\textcolor{totallyfake}{A}", "x+\\text{A\u{10fffd}B}"] {
        let source = format!("A=(0,0)\nL=formula(A,{})", json!(latex));
        let error = app.request(json!({"op":"apply","source":source}));
        assert_eq!(error["ok"], false);
        assert!(error["error"].as_str().unwrap().contains("Line 2"));
        assert_eq!(app.export(), fixed);
    }
    assert_eq!(
        app.request(json!({"op":"export","format":"bad"}))["ok"],
        false
    );
    app.finish();
}

#[test]
fn mcp_construction_style_batches_are_atomic_and_reset_keeps_the_geometry() {
    let mut app = Client::start("--mcp", None);
    let created = app.tool(
        1,
        "scene.apply",
        json!({"revision":0,"preview":false,"edits":[
            {"op":"apply","source":include_str!("../examples/tangents.txt")},
            {"op":"style","name":"axis","width":4,"dash":"dashed","opacity":0.55},
            {"op":"style","name":"c","fill":"#bada55"}
        ]}),
    );
    assert_eq!(created["isError"], false, "{created}");
    let scene: Value =
        serde_json::from_str(created["content"][0]["text"].as_str().unwrap()).unwrap();
    let rev = &scene["revision"];
    let line = scene["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == "axis")
        .unwrap();
    assert_eq!(line["kind"], "bisector");
    assert_eq!(line["width"], 4.);
    assert_eq!(line["dash"], "dashed");
    let invalid = app.tool(
        2,
        "scene.apply",
        json!({"revision":rev,"preview":false,"edits":[
            {"op":"resetstyle","name":"axis"},
            {"op":"style","name":"T","fill":"#ffaaaa"}
        ]}),
    );
    assert_eq!(invalid["isError"], true);
    let before = app.tool(3, "render.preview", json!({}));
    let svg = before["content"][0]["text"].as_str().unwrap();
    assert!(svg.contains("stroke-dasharray=\"16 8\"") && svg.contains("opacity=\"0.55\""));
    let reset = app.tool(
        4,
        "scene.apply",
        json!({"revision":rev,"preview":false,"edits":[
            {"op":"resetstyle","name":"axis"}
        ]}),
    );
    assert_eq!(reset["isError"], false);
    let after: Value = serde_json::from_str(reset["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(after["source"], scene["source"]);
    assert_eq!(after["points"], scene["points"]);
    assert_eq!(after["revision"], rev.as_u64().unwrap() + 1);
    app.finish();
}
