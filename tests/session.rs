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
            "geometryDiagnostics",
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

#[test]
fn desktop_updates_measurement_text_separately_from_unrounded_values() {
    let mut app = Client::start("--session", None);
    let source = include_str!("../examples/measurements.txt");
    let initial = app.request(json!({"op":"new","source":source}));
    let rows = initial["objects"].as_array().unwrap();
    let row = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    let key = |name: &str| row(name)["id"].to_string();
    for (target, label, quantity) in [
        ("edge", "dist", "length"),
        ("outer", "radius", "radius"),
        ("corner", "opening", "angle"),
        ("frame", "area", "area"),
        ("C", "coords", "coordinates"),
    ] {
        assert_eq!(row(target)["quantity"], quantity);
        assert_eq!(row(label)["quantity"], quantity);
        assert_eq!(row(label)["measure"], row(target)["measure"]);
        assert_eq!(row(label)["inputs"], json!([row(target)["id"]]));
    }
    let style = app.request(json!({"op":"style","name":"dist","precision":1,"unit":"cm"}));
    assert_eq!(style["displays"], json!({(key("dist")):"5.0 cm"}));
    assert!(style.get("measurements").is_none());
    let valid = app.export();
    let mut drag = json!({"op":"move","name":"C","x":2,"y":0,"preview":true});
    let preview = app.request(&drag);
    assert_eq!(preview["ok"], true);
    assert!(preview.get("measurements").is_none() && preview.get("displays").is_none());
    assert_eq!(app.export(), valid);
    drag["preview"] = false.into();
    let flat = app.request(&drag);
    assert_eq!(
        flat["displays"],
        json!({
            (key("dist")):"2.0 cm", (key("radius")):null, (key("opening")):null,
            (key("area")):"0.00", (key("coords")):"(2.00, 0.00)"
        })
    );
    assert_eq!(flat["measurements"][key("coords")], json!([2., 0.]));
    assert_eq!(flat["measurements"][key("area")], 0.);
    assert_eq!(flat["measurements"].get(key("radius")), Some(&Value::Null));
    let restored = app.request(json!({"op":"undo"}));
    assert_eq!(restored["displays"][key("opening")], "90.00°");
    assert_eq!(restored["displays"][key("radius")], "2.50");
    assert_eq!(app.export(), valid);

    // The vertex A stays fixed while the angle changes.
    let tilted = app.request(json!({"op":"move","name":"C","x":1,"y":1}));
    assert_eq!(tilted["displays"][key("opening")], "45.00°");
    assert_eq!(tilted["measurements"][key("opening")], 45.);
    assert_eq!(tilted["displays"][key("dist")], "3.2 cm");
    let length = tilted["measurements"][key("dist")].as_f64().unwrap();
    assert!((length - 10_f64.sqrt()).abs() < 1e-14);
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
fn mcp_exposes_degrees_for_radian_labels_and_reports_unavailable_exports() {
    let mut app = Client::start("--mcp", None);
    let scene = |reply: Value| -> Value {
        assert_eq!(reply["isError"], false, "{reply}");
        serde_json::from_str(reply["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let source = "O=(0,0)\nA=(4,0)\nB=(0,3)\ncorner=rightangle(A,O,B)\nopening=measure(corner)";
    let initial = scene(app.tool(
        1,
        "scene.apply",
        json!({"revision":0,"preview":false,"edits":[
            {"op":"apply","source":source},
            {"op":"style","name":"opening","unit":"rad","precision":3}
        ]}),
    ));
    let rows = &initial["objects"];
    for row in [&rows[3], &rows[4]] {
        assert_eq!(row["quantity"], "angle");
        assert_eq!(row["measure"], 90.);
    }
    assert_eq!(rows[4]["display"], "1.571 rad");
    let invalid = scene(app.tool(
        2,
        "scene.apply",
        json!({"revision":initial["revision"],"preview":false,
            "edits":[{"op":"move","name":"B","x":1,"y":3}]}),
    ));
    let inspected = scene(app.tool(3, "scene.inspect", json!({})));
    assert_eq!(inspected, invalid);
    let label = &inspected["objects"][4];
    assert_eq!(label["quantity"], "angle");
    assert_eq!(label.get("measure"), Some(&Value::Null));
    assert_eq!(label.get("display"), Some(&Value::Null));
    let preview = app.tool(4, "render.preview", json!({}));
    assert_eq!(preview["isError"], true);
    let error = preview["content"][0]["text"].as_str().unwrap();
    assert!(
        error.contains("corner") && error.contains("opening"),
        "{error}"
    );
    scene(app.tool(
        5,
        "scene.apply",
        json!({"revision":invalid["revision"],"preview":false,
            "edits":[{"op":"visibility","name":"opening","visible":false}]}),
    ));
    assert_eq!(app.tool(6, "render.preview", json!({}))["isError"], false);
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
        let style = variants
            .iter()
            .find(|v| v["properties"]["op"]["const"] == "style")
            .unwrap();
        let fields = &style["properties"];
        assert_eq!(fields["precision"]["type"], "integer");
        assert_eq!(fields["precision"]["minimum"], 0);
        assert_eq!(fields["precision"]["maximum"], 9);
        let units = fields["unit"]["enum"].as_array().unwrap();
        assert!(units.contains(&json!("cm")) && units.contains(&json!("rad")));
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

#[test]
fn common_point_and_radius_are_shared_by_mcp_and_desktop() {
    let source="A=(0,0)\nB=(4,0)\nC=(0,4)\nD=(4,4)\nl=line(A,D)\nm=line(B,C)\nn=line(A,B)\nR=common(l,m,n)";
    // The third line initially misses the first two lines' crossing.
    let mut mcp = Client::start("--mcp", None);
    let mut desktop = Client::start("--session", None);
    let first = desktop.request(json!({"op":"apply","source":source}));
    assert_eq!(first["ok"], true);
    let m = mcp.tool(
        1,
        "scene.apply",
        json!({"revision":0,"preview":false,"edits":[{"op":"apply","source":source}]}),
    );
    assert_eq!(m["isError"], false);
    let state: Value = serde_json::from_str(m["content"][0]["text"].as_str().unwrap()).unwrap();
    let edit = json!({"op":"apply","source":source.replace("n=line(A,B)","n=line(C,D)\nE=(2,0)\nF=(2,4)\nn2=line(E,F)").replace("R=common(l,m,n)","R=common(l,m,n2)")});
    let reply = desktop.request(edit.clone());
    assert_eq!(reply["ok"], true);
    let style = json!({"op":"style","name":"R","pointRadius":2.5});
    assert_eq!(desktop.request(style.clone())["ok"], true);
    let reply = mcp.tool(
        2,
        "scene.apply",
        json!({"revision":state["revision"],"preview":false,"edits":[edit,style]}),
    );
    assert_eq!(reply["isError"], false);
    let state: Value = serde_json::from_str(reply["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        state["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["name"] == "R")
            .unwrap()["pointRadius"],
        2.5
    );
    assert_eq!(
        mcp.tool(3, "render.preview", json!({}))["content"][0]["text"],
        desktop.export()
    );
    mcp.finish();
    desktop.finish();
}
#[test]
fn session_switches_language_without_editing_or_resetting_history() {
    let mut app = Client::start("--session", None);
    let source = json!({"op":"apply","source":"A=(0,0)\ns=segment(A,A)"});
    let before = app.request(&source);
    assert_eq!(before["warnings"], json!(["s: The two points coincide."]));
    let expected = json!([{"objectId":before["document"]["objects"]["s"]["id"],
                          "line":2,"code":"coincident"}]);
    assert_eq!(before["geometryDiagnostics"], expected);
    let switched = app.request(json!({"op":"language","language":"zh_CN"}));
    assert_eq!(switched["ok"], true);
    assert_eq!(switched["geometryDiagnostics"], expected);
    assert_eq!(switched["warnings"], json!(["s：两点重合"]));
    for field in ["revision", "canUndo", "canRedo"] {
        assert_eq!(before[field], switched[field]);
    }
    assert!(switched.get("serial").is_none());
    assert!(switched.get("document").is_none());
    let invalid = app.request(json!({"op":"apply","source":"A=(1,2)\ns=segment(A,B)"}));
    assert_eq!(invalid["error"], "第 2 行：未定义“B”");
    let rejected = app.request(json!({"op":"language","language":"unsupported"}));
    assert_eq!(rejected["ok"], false);
    let undo = app.request(json!({"op":"undo"}));
    assert_eq!(undo["ok"], true);
    let redo = app.request(json!({"op":"redo"}));
    assert_eq!(redo["warnings"], switched["warnings"]);
    assert_eq!(redo["geometryDiagnostics"], expected);
    assert_eq!(undo["geometryDiagnostics"], json!([]));
    let english = app.request(json!({"op":"language","language":"en"}));
    assert_eq!(english["warnings"], before["warnings"]);
    assert_eq!(english["revision"], redo["revision"]);
    let restored = app.request(json!({"op":"inspect"}));
    assert_eq!(restored["document"], before["document"]);
    app.finish();
}

#[test]
fn multi_edit_clipboard_and_translate_are_atomic() {
    let mut app = Client::start("--session", None);
    let source =
        "A=(0,0)\nB=(4,0)\ns=segment(A,B) # A B\nM=midpoint(A,B)\nt=text(M,\"A B\")\nZ=(9,9)";
    let start = app.request(json!({"op":"new","source":source}));
    assert_eq!(start["ok"], true);
    let style = app.request(json!({"op":"batch","edits":[
        {"op":"style","name":"s","color":"#123456"},
        {"op":"visibility","name":"A","visible":false},
        {"op":"pointlabel","name":"B","visible":false},
        {"op":"lock","name":"B","locked":true}
    ]}));
    assert_eq!(style["ok"], true);
    assert_eq!(style["revision"], start["revision"].as_u64().unwrap() + 1);
    let before = app.request(json!({"op":"inspect"}));
    let failed = app.request(json!({"op":"batch","edits":[
        {"op":"move","name":"A","x":7,"y":8},
        {"op":"move","name":"B","x":8,"y":9}
    ]}));
    assert_eq!(failed["ok"], false);
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        before["document"]
    );
    let locked = app.request(json!({"op":"translate","names":["s","M"],"delta":[1,2]}));
    assert_eq!(locked["ok"], false);
    let clip = app.request(json!({"op":"copy","names":["s","t"]}));
    assert_eq!(clip["ok"], true);
    let payload = clip["payload"].clone();
    assert_eq!(payload["objects"].as_object().unwrap().len(), 5);
    assert_eq!(payload["objects"]["B"]["locked"], true);
    assert_eq!(payload["objects"]["A"]["hidden"], true);
    assert_eq!(payload["objects"]["s"]["color"], "#123456");
    assert!(!payload["source"].as_str().unwrap().contains("Z="));
    let paste = app.request(json!({"op":"paste","payload":payload,"offset":[2,3]}));
    assert_eq!(paste["ok"], true, "{paste}");
    assert_eq!(paste["pasted"], json!(["s_2", "t_2"]));
    assert_eq!(paste["pastedIds"].as_array().unwrap().len(), 2);
    let copied = app.request(json!({"op":"inspect"}));
    let code = copied["document"]["source"].as_str().unwrap();
    assert!(code.contains("A_2=(2,3)") && code.contains("B_2=(6,3)"));
    assert!(code.contains("s_2=segment(A_2,B_2) # A B"));
    assert!(code.contains("t_2=text(M_2,\"A B\")"));
    assert_eq!(copied["document"]["objects"]["s_2"]["color"], "#123456");
    assert_eq!(copied["document"]["objects"]["B_2"]["locked"], true);
    assert_ne!(
        copied["document"]["objects"]["B_2"]["id"],
        copied["document"]["objects"]["B"]["id"]
    );
    let undo = app.request(json!({"op":"undo"}));
    assert_eq!(undo["ok"], true);
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        before["document"]
    );
    let bad = app.request(json!({"op":"paste","payload":{"source":"A=(0,0)","selected":["A"],"objects":{}},"offset":[0,0]}));
    assert_eq!(bad["ok"], false);
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        before["document"]
    );
    app.request(json!({"op":"lock","name":"B","locked":false}));
    let unlocked = app.request(json!({"op":"inspect"}));
    let preview =
        app.request(json!({"op":"translate","names":["s","M","A"],"delta":[3,2],"preview":true}));
    assert_eq!(preview["ok"], true, "{preview}");
    assert_eq!(preview["revision"], unlocked["revision"]);
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        unlocked["document"]
    );
    let commit = app.request(json!({"op":"translate","names":["s","M","A"],"delta":[3,2]}));
    assert_eq!(commit["ok"], true);
    let moved = app.request(json!({"op":"inspect"}));
    let code = moved["document"]["source"].as_str().unwrap();
    assert!(code.contains("A=(3,2)") && code.contains("B=(7,2)") && code.contains("Z=(9,9)"));
    app.request(json!({"op":"undo"}));
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        unlocked["document"]
    );
    let dependencies = app.request(json!({"op":"dependencies","names":["A","s","M"]}));
    assert_eq!(dependencies["dependents"], json!(["t"]));
    assert_eq!(
        app.request(json!({"op":"deleteMany","names":["A","s","M"],"cascade":false}))["ok"],
        false
    );
    app.request(json!({"op":"lock","name":"t","locked":true}));
    assert_eq!(
        app.request(json!({"op":"deleteMany","names":["A","s","M"],"cascade":true}))["ok"],
        false
    );
    app.request(json!({"op":"lock","name":"t","locked":false}));
    assert_eq!(
        app.request(json!({"op":"deleteMany","names":["A","s","M"],"cascade":true}))["ok"],
        true
    );
    let remaining = app.request(json!({"op":"inspect"}));
    assert_eq!(
        remaining["document"]["objects"].as_object().unwrap().len(),
        2
    );
    assert!(remaining["document"]["objects"]["B"].is_object());
    assert!(remaining["document"]["objects"]["Z"].is_object());
    app.finish();

    let mut destination = Client::start("--session", None);
    destination.request(json!({"op":"new","source":"A=(7,8)\nA_2=(1,1)"}));
    let pasted = destination.request(json!({"op":"paste","payload":payload,"offset":[-1,-2]}));
    assert_eq!(pasted["ok"], true);
    let result = destination.request(json!({"op":"inspect"}));
    let code = result["document"]["source"].as_str().unwrap();
    assert!(code.contains("A=(7,8)") && code.contains("A_2=(1,1)") && code.contains("A_3=(-1,-2)"));
    assert!(code.contains("s=segment(A_3,B) # A B"));
    destination.finish();
}

#[test]
fn legend_translation_uses_only_the_anchor_but_copy_includes_the_swatches() {
    let mut app = Client::start("--session", None);
    let source = "L=(0,0)\nA=(1,0)\nB=(2,0)\ns=segment(A,B)\nkey=legend(L,s,\"series\")";
    assert_eq!(app.request(json!({"op":"new","source":source}))["ok"], true);
    app.request(json!({"op":"lock","name":"A","locked":true}));
    let moved = app.request(json!({"op":"translate","names":["key"],"delta":[2,3]}));
    assert_eq!(moved["ok"], true, "{moved}");
    let inspect = app.request(json!({"op":"inspect"}));
    let code = inspect["document"]["source"].as_str().unwrap();
    assert!(code.contains("L=(2,3)") && code.contains("A=(1,0)") && code.contains("B=(2,0)"));
    let copied = app.request(json!({"op":"copy","names":["key"]}));
    assert_eq!(copied["payload"]["objects"].as_object().unwrap().len(), 5);
    app.finish();
}

#[test]
fn arrange_points_and_independent_constructions_preserves_mathematics() {
    let mut app = Client::start("--session", None);
    let source = "A=(0,0)\nB=(4,3)\nC=(12,2)\nlineAB=line(A,B)\ns=segment(A,B)\nD=(2,7)\nE=(7,7)\nt=segment(D,E)\nM=midpoint(A,B)";
    let before = app.request(json!({"op":"new","source":source}));
    assert_eq!(before["ok"], true, "{before}");
    let aligned = app.request(json!({"op":"arrange","names":["C","A","B"],"mode":"hcenter"}));
    assert_eq!(aligned["ok"], true, "{aligned}");
    assert_eq!(
        aligned["revision"],
        before["revision"].as_u64().unwrap() + 1
    );
    let scene = app.request(json!({"op":"inspect"}));
    let points = |scene: &Value, name: &str| {
        let handle = scene["upsert"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["point"]["name"] == name)
            .unwrap();
        [
            handle["point"]["x"].as_f64().unwrap(),
            handle["point"]["y"].as_f64().unwrap(),
        ]
    };
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-8, "{a} != {b}");
    for (name, y) in [("A", 0.), ("B", 3.), ("C", 2.)] {
        let [x, v] = points(&scene, name);
        near(x, 6.);
        near(v, y);
    }
    let no_change = app.request(json!({"op":"arrange","names":["A","B","C"],"mode":"hcenter"}));
    assert_eq!(no_change["revision"], aligned["revision"]);
    app.request(json!({"op":"undo"}));
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        before["document"]
    );

    let spaced =
        app.request(json!({"op":"arrange","names":["B","C","A"],"mode":"distribute_horizontal"}));
    assert_eq!(spaced["ok"], true, "{spaced}");
    let scene = app.request(json!({"op":"inspect"}));
    near(points(&scene, "A")[0], 0.);
    near(points(&scene, "B")[0], 6.);
    near(points(&scene, "C")[0], 12.);
    app.request(json!({"op":"undo"}));

    for (names, mode) in [
        (json!(["A", "s"]), "left"),                // shared roots
        (json!(["lineAB", "s"]), "top"),            // infinite object
        (json!(["A", "B"]), "distribute_vertical"), // too few objects
    ] {
        assert_eq!(
            app.request(json!({"op":"arrange","names":names,"mode":mode}))["ok"],
            false
        );
        assert_eq!(
            app.request(json!({"op":"inspect"}))["document"],
            before["document"]
        );
    }
    app.request(json!({"op":"lock","name":"B","locked":true}));
    let locked = app.request(json!({"op":"inspect"}));
    assert_eq!(
        app.request(json!({"op":"arrange","names":["M","t"],"mode":"top"}))["ok"],
        false
    );
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        locked["document"]
    );
    app.request(json!({"op":"lock","name":"B","locked":false}));
    let prior = app.request(json!({"op":"inspect"}));
    let shifted = app.request(json!({"op":"arrange","names":["s","t"],"mode":"top"}));
    assert_eq!(shifted["ok"], true, "{shifted}");
    let scene = app.request(json!({"op":"inspect"}));
    let bounds = |scene: &Value, name: &str| {
        let id = scene["document"]["objects"][name]["id"].clone();
        let node = scene["upsert"]
            .as_array()
            .unwrap()
            .iter()
            .find(|node| node["id"] == id && node["layer"] != 3)
            .unwrap();
        node["bounds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    near(bounds(&scene, "s")[1], bounds(&scene, "t")[1]);
    let a = points(&scene, "A");
    let b = points(&scene, "B");
    let d = points(&scene, "D");
    let e = points(&scene, "E");
    near(b[0] - a[0], 4.);
    near(b[1] - a[1], 3.);
    near(e[0] - d[0], 5.);
    near(e[1] - d[1], 0.);
    let middle = points(&scene, "M");
    near(middle[0], a[0].midpoint(b[0]));
    near(middle[1], a[1].midpoint(b[1]));
    app.request(json!({"op":"undo"}));
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        prior["document"]
    );
    app.finish();
}

#[test]
fn standalone_annotation_alignment_and_distribution_move_offsets_not_anchors() {
    let mut app = Client::start("--session", None);
    let source = "A=(0,0)\nB=(4,0)\ns=segment(A,B)\nf=formula(A,\"x\")\nt=text(B,\"long caption\")\nm=measure(s)\nkey=legend(A,s,\"series\")";
    assert_eq!(app.request(json!({"op":"new","source":source}))["ok"], true);
    let before = app.request(json!({"op":"inspect"}));
    assert_eq!(
        app.request(json!({"op":"arrange","names":["f","A"],"mode":"left"}))["ok"],
        false
    );
    let change = app.request(json!({"op":"arrange","names":["f","t","m","key"],"mode":"left"}));
    assert_eq!(change["ok"], true, "{change}");
    let after = app.request(json!({"op":"inspect"}));
    assert_eq!(after["document"]["source"], before["document"]["source"]);
    let bounds = |scene: &Value, name: &str, axis: usize| {
        let id = &scene["document"]["objects"][name]["id"];
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for node in scene["upsert"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|node| &node["id"] == id)
        {
            low = low.min(node["bounds"][axis].as_f64().unwrap());
            high = high.max(node["bounds"][axis + 2].as_f64().unwrap());
        }
        [low, high]
    };
    let left = bounds(&after, "f", 0)[0];
    for name in ["t", "m", "key"] {
        assert!(
            (bounds(&after, name, 0)[0] - left).abs() < 1e-8,
            "{name}: {}",
            bounds(&after, name, 0)[0]
        );
        assert!(after["document"]["objects"][name]["offset"].is_array());
    }
    let spaced = app
        .request(json!({"op":"arrange","names":["key","f","m","t"],"mode":"distribute_vertical"}));
    assert_eq!(spaced["ok"], true, "{spaced}");
    let scene = app.request(json!({"op":"inspect"}));
    assert_eq!(scene["document"]["source"], before["document"]["source"]);
    let mut centers: Vec<_> = ["key", "f", "m", "t"]
        .iter()
        .map(|n| {
            let [lo, hi] = bounds(&scene, n, 1);
            lo.midpoint(hi)
        })
        .collect();
    centers.sort_by(f64::total_cmp);
    let spacing = centers[1] - centers[0];
    for pair in centers.windows(2) {
        assert!((pair[1] - pair[0] - spacing).abs() < 1e-8);
    }
    app.request(json!({"op":"undo"}));
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        after["document"]
    );
    app.request(json!({"op":"undo"}));
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        before["document"]
    );
    app.finish();
}

#[test]
fn document_publication_scale_survives_history_and_reopen_and_controls_region_exports() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut app = Client::start("--session", None);
    let created =
        app.request(json!({"op":"new","source":"A=(0,0)\nB=(4,0)\ns=segment(A,B)\nm=measure(s)"}));
    let mut doc = created["document"].clone();
    doc["frame"] = json!({"center":[0,0],"scale":96});
    let opened = app.request(json!({"op":"open","document":doc}));
    assert_eq!(opened["ok"], true);
    let before = opened["objects"].clone();
    let publication = json!({"mmPerWorldUnit":12.7,"modelUnit":"cm"});
    let edited = app.request(json!({"op":"publicationScale","publication":publication}));
    assert_eq!(edited["ok"], true);
    assert_eq!(edited["publication"], publication);
    assert!(edited.get("textEdit").is_none());
    let persisted = app.request(json!({"op":"inspect"}));
    assert_eq!(persisted["objects"], before);
    assert_eq!(persisted["document"]["source"], doc["source"]);
    assert_eq!(persisted["document"]["publication"], publication);
    let region = json!([300, 200, 684, 392]);
    // 384 projected px / 96 px per unit * 12.7 mm per unit = 50.8 mm.
    let svg = app.request(json!({"op":"export","format":"svg","region":region}));
    assert!(svg["svg"]
        .as_str()
        .unwrap()
        .contains(r#"width="192" height="96""#));
    let pdf = app.request(json!({"op":"export","format":"pdf","region":region}));
    let pdf = String::from_utf8(STANDARD.decode(pdf["base64"].as_str().unwrap()).unwrap()).unwrap();
    assert!(pdf.contains("/MediaBox [0 0 144 72]"));
    let override_size =
        app.request(json!({"op":"export","format":"svg","region":region,"width":384}));
    assert!(override_size["svg"]
        .as_str()
        .unwrap()
        .contains(r#"width="384" height="192""#));
    assert_eq!(
        app.request(json!({"op":"undo"}))["publication"],
        Value::Null
    );
    assert_eq!(
        app.request(json!({"op":"redo"}))["publication"],
        publication
    );
    assert_eq!(
        app.request(json!({"op":"open","document":persisted["document"]}))["ok"],
        true
    );
    let again = app.request(json!({"op":"export","format":"svg","region":region}));
    assert_eq!(again["svg"], svg["svg"]);
    let bad = app.request(json!({"op":"publicationScale","publication":{"mmPerWorldUnit":0}}));
    assert_eq!(bad["ok"], false);
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"]["publication"],
        publication
    );
    app.finish();
}

#[test]
fn mcp_arrange_preview_and_commit_share_the_same_operation() {
    let mut app = Client::start("--mcp", None);
    let decode = |reply: Value| -> Value {
        assert_eq!(reply["isError"], false, "{reply}");
        serde_json::from_str(reply["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let created = decode(app.tool(
        1,
        "scene.apply",
        json!({"revision":0,"preview":false,"edits":[
            {"op":"apply","source":"A=(0,0)\nB=(4,6)\nC=(8,3)"}
        ]}),
    ));
    let edits = json!([{"op":"arrange","names":["A","B","C"],"mode":"bottom"}]);
    let preview = decode(app.tool(
        2,
        "scene.apply",
        json!({"revision":created["revision"],"preview":true,"edits":edits}),
    ));
    assert_eq!(preview["revision"], created["revision"]);
    assert_eq!(decode(app.tool(3, "scene.inspect", json!({}))), created);
    assert!(preview["source"].as_str().unwrap().contains("A=(0,0)"));
    assert!(preview["source"].as_str().unwrap().contains("B=(4,0)"));
    assert!(preview["source"].as_str().unwrap().contains("C=(8,0)"));
    let commit = decode(app.tool(
        4,
        "scene.apply",
        json!({"revision":created["revision"],"preview":false,"edits":edits}),
    ));
    assert_eq!(commit["source"], preview["source"]);
    assert_eq!(
        commit["revision"],
        created["revision"].as_u64().unwrap() + 1
    );
    let right = decode(app.tool(
        5,
        "scene.apply",
        json!({"revision":commit["revision"],"preview":false,
        "edits":[{"op":"arrange","names":["A","B","C"],"mode":"right"}]}),
    ));
    assert!(right["source"].as_str().unwrap().contains("A=(8,0)"));
    assert!(right["source"].as_str().unwrap().contains("B=(8,0)"));
    app.finish();
}

#[test]
fn equal_edge_gaps_keep_outer_objects_fixed_and_reject_insufficient_span() {
    let mut app = Client::start("--session", None);
    let source = "A=(0,0)\nB=(1,0)\ns1=segment(A,B)\nC=(2,1)\nD=(5,1)\ns2=segment(C,D)\nE=(8,3)\nF=(10,3)\ns3=segment(E,F)\nG=(15,2)\nH=(19,2)\ns4=segment(G,H)";
    let before = app.request(json!({"op":"new","source":source}));
    assert_eq!(before["ok"], true);
    let bounds = |scene: &Value, name: &str, axis: usize| {
        let id = &scene["document"]["objects"][name]["id"];
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for node in scene["upsert"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|node| &node["id"] == id)
        {
            low = low.min(node["bounds"][axis].as_f64().unwrap());
            high = high.max(node["bounds"][axis + 2].as_f64().unwrap());
        }
        [low, high]
    };
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-8, "{a} != {b}");
    let ordered = |scene: &Value, names: &[&str], axis| {
        names
            .iter()
            .map(|name| bounds(scene, name, axis))
            .collect::<Vec<_>>()
    };
    let names = ["s1", "s2", "s3", "s4"];
    let original = ordered(&before, &names, 0);
    let distributed = app.request(
        json!({"op":"arrange","names":["s4","s1","s3","s2"],"mode":"distribute_horizontal_gaps"}),
    );
    assert_eq!(distributed["ok"], true, "{distributed}");
    let result = app.request(json!({"op":"inspect"}));
    let edges = ordered(&result, &names, 0);
    for i in [0, 3] {
        near(edges[i][0], original[i][0]);
        near(edges[i][1], original[i][1]);
    }
    let gap = edges[1][0] - edges[0][1];
    assert!(gap > 0.);
    for pair in edges.windows(2) {
        near(pair[1][0] - pair[0][1], gap);
    }
    for (edge, initial) in edges.iter().zip(original) {
        near(edge[1] - edge[0], initial[1] - initial[0]);
    }
    // Unequal widths: equal painted edge gaps deliberately differ from equal center spacing.
    assert!(
        ((edges[1][0] + edges[1][1]) / 2.
            - (edges[0][0] + edges[0][1]) / 2.
            - ((edges[3][0] + edges[3][1]) / 2. - (edges[2][0] + edges[2][1]) / 2.))
            .abs()
            > 1.
    );
    app.request(json!({"op":"undo"}));
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        before["document"]
    );

    let source = "A=(0,0)\nf=formula(A,\"x\")\nt=text(A,\"very long caption\")\nu=text(A,\"a\")\nv=formula(A,\"y\")";
    assert_eq!(app.request(json!({"op":"new","source":source}))["ok"], true);
    let names = ["f", "t", "u", "v"];
    let edits: Vec<_> = names
        .iter()
        .zip([-300, -80, 100, 300])
        .zip([12, 30, 18, 24])
        .flat_map(|((name, xy), font)| {
            [
                json!({"op":"style","name":name,"fontSize":font}),
                json!({"op":"label","name":name,"offset":[xy,xy]}),
            ]
        })
        .collect();
    assert_eq!(app.request(json!({"op":"batch","edits":edits}))["ok"], true);
    for (axis, mode) in [
        (0, "distribute_horizontal_gaps"),
        (1, "distribute_vertical_gaps"),
    ] {
        let before = app.request(json!({"op":"inspect"}));
        let original = ordered(&before, &names, axis);
        let change = app.request(json!({"op":"arrange","names":names,"mode":mode}));
        assert_eq!(change["ok"], true, "{change}");
        let result = app.request(json!({"op":"inspect"}));
        let edges = ordered(&result, &names, axis);
        let gap = edges[1][0] - edges[0][1];
        assert!(gap >= 0.);
        for pair in edges.windows(2) {
            near(pair[1][0] - pair[0][1], gap);
        }
        for i in [0, 3] {
            near(edges[i][0], original[i][0]);
            near(edges[i][1], original[i][1]);
        }
        assert_eq!(result["document"]["source"], before["document"]["source"]);
        app.request(json!({"op":"undo"}));
        assert_eq!(
            app.request(json!({"op":"inspect"}))["document"],
            before["document"]
        );
    }
    let edits: Vec<_> = names
        .iter()
        .map(|name| json!({"op":"label","name":name,"offset":[0,0]}))
        .collect();
    assert_eq!(app.request(json!({"op":"batch","edits":edits}))["ok"], true);
    let overlapping = app.request(json!({"op":"inspect"}));
    let rejected =
        app.request(json!({"op":"arrange","names":names,"mode":"distribute_horizontal_gaps"}));
    assert_eq!(rejected["ok"], false);
    assert!(rejected["error"]
        .as_str()
        .unwrap()
        .contains("Move the outer objects farther apart"));
    let still = app.request(json!({"op":"inspect"}));
    assert_eq!(still["revision"], overlapping["revision"]);
    assert_eq!(still["document"], overlapping["document"]);
    app.finish();
}

#[test]
fn append_document_remaps_the_entire_editable_drawing_without_replacing_target() {
    let mut donor_app = Client::start("--session", None);
    let source = "# Donor construction A s\ns = segment(A, B) # A B\nA = (1.000, -0.0)\nB = (5e0, 0)\nA_2=(8,9)\n\n# Donor labels\nP=midpoint(A,B)\nm=measure(s)\nt=text(P,\"A s\")\n";
    let created = donor_app.request(json!({"op":"new","source":source}));
    assert_eq!(created["ok"], true);
    let styled = donor_app.request(json!({"op":"batch","edits":[
        {"op":"style","name":"s","color":"#224466","width":3.0,"opacity":0.75},
        {"op":"style","name":"m","precision":3,"unit":"mm"},
        {"op":"label","name":"t","offset":[35.0,-20.0]},
        {"op":"visibility","name":"A","visible":false},
        {"op":"pointlabel","name":"B","visible":false},
        {"op":"lock","name":"B","locked":true}
    ]}));
    assert_eq!(styled["ok"], true, "{styled}");
    let donor = donor_app.request(json!({"op":"inspect"}));
    let mut donor_doc = donor["document"].clone();
    donor_doc["frame"] = json!({"center":[0,0],"scale":12});
    donor_doc["publication"] = json!({"mmPerWorldUnit":18,"modelUnit":"donor"});
    donor_app.finish();

    let mut app = Client::start("--session", None);
    let target_source = "# Target A\nA=(100,100)\nA_2=(103,100)\ns=segment(A,A_2)";
    let target = app.request(json!({"op":"new","source":target_source}));
    let mut target_doc = target["document"].clone();
    target_doc["frame"] = json!({"center":[100,100],"scale":45});
    target_doc["publication"] = json!({"mmPerWorldUnit":2,"modelUnit":"target"});
    let opened = app.request(json!({"op":"open","document":target_doc}));
    assert_eq!(opened["ok"], true);
    let prior = app.request(json!({"op":"inspect"}));
    let prior_max = prior["document"]["objects"]
        .as_object()
        .unwrap()
        .values()
        .map(|item| item["id"].as_u64().unwrap())
        .max()
        .unwrap();
    let append = app.request(json!({"op":"appendDocument","document":donor_doc}));
    assert_eq!(append["ok"], true, "{append}");
    assert_eq!(append["revision"], prior["revision"].as_u64().unwrap() + 1);
    assert_eq!(
        append["pasted"],
        json!(["s_2", "A_3", "B", "A_2_2", "P", "m", "t"])
    );
    assert!(append["pastedIds"]
        .as_array()
        .unwrap()
        .iter()
        .all(|id| id.as_u64().unwrap() > prior_max));
    let imported = app.request(json!({"op":"inspect"}));
    let doc = &imported["document"];
    let code = doc["source"].as_str().unwrap();
    assert!(code.starts_with(target_source));
    assert!(code.contains("\n\n# Donor construction A s\ns_2 = segment(A_3, B) # A B\nA_3 = (1.000, -0.0)\nB = (5e0, 0)\nA_2_2=(8,9)\n\n# Donor labels\nP=midpoint(A_3,B)\nm=measure(s_2)\nt=text(P,\"A s\")\n"));
    assert_eq!(doc["frame"], prior["document"]["frame"]);
    assert_eq!(doc["publication"], prior["document"]["publication"]);
    for name in ["A", "A_2", "s"] {
        assert_eq!(doc["objects"][name], prior["document"]["objects"][name]);
    }
    for (old, new) in [
        ("A", "A_3"),
        ("A_2", "A_2_2"),
        ("B", "B"),
        ("s", "s_2"),
        ("P", "P"),
        ("m", "m"),
        ("t", "t"),
    ] {
        let mut expected = donor_doc["objects"][old].clone();
        expected["id"] = doc["objects"][new]["id"].clone();
        assert_eq!(doc["objects"][new], expected, "{new}");
    }
    let imported_m = imported["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == "m")
        .unwrap();
    assert_eq!(imported_m["measure"], 4.0);
    assert_eq!(imported_m["display"], "4.000 mm");

    let second = app.request(json!({"op":"appendDocument","document":donor_doc}));
    assert_eq!(second["ok"], true);
    assert_eq!(second["pasted"].as_array().unwrap().len(), 7);
    let repeated = app.request(json!({"op":"inspect"}));
    let items = repeated["document"]["objects"].as_object().unwrap();
    assert_eq!(items.len(), 17);
    assert_eq!(
        items
            .values()
            .map(|v| v["id"].as_u64().unwrap())
            .collect::<std::collections::HashSet<_>>()
            .len(),
        17
    );
    for (name, item) in doc["objects"].as_object().unwrap() {
        assert_eq!(&items[name], item);
    }
    let mut bad = donor_doc.clone();
    bad["objects"].as_object_mut().unwrap().remove("B");
    assert_eq!(
        app.request(json!({"op":"appendDocument","document":bad}))["ok"],
        false
    );
    let mut bad = donor_doc.clone();
    bad["frame"]["scale"] = json!(0);
    assert_eq!(
        app.request(json!({"op":"appendDocument","document":bad}))["ok"],
        false
    );
    let mut bad = donor_doc.clone();
    bad["objects"]["A"]["id"] = bad["objects"]["B"]["id"].clone();
    assert_eq!(
        app.request(json!({"op":"appendDocument","document":bad}))["ok"],
        false
    );
    let unchanged = app.request(json!({"op":"inspect"}));
    assert_eq!(unchanged["revision"], repeated["revision"]);
    assert_eq!(unchanged["document"], repeated["document"]);
    app.request(json!({"op":"undo"}));
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        imported["document"]
    );
    app.request(json!({"op":"undo"}));
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        prior["document"]
    );
    app.request(json!({"op":"redo"}));
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        imported["document"]
    );
    app.request(json!({"op":"redo"}));
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        repeated["document"]
    );
    app.finish();

    let mut blank = Client::start("--session", None);
    let merged = blank.request(json!({"op":"appendDocument","document":donor_doc}));
    assert_eq!(merged["ok"], true, "{merged}");
    let result = blank.request(json!({"op":"inspect"}));
    assert_eq!(result["document"]["source"], source);
    assert!(result["document"].get("frame").is_none());
    assert!(result["document"].get("publication").is_none());
    blank.finish();
}

#[test]
fn expanded_capacity_preserves_native_merge_history_and_atomic_failure() {
    // Exercise the actual JSON session with a 1024-object donor and 2048-object
    // merged model. Hide point names for this protocol correctness test;
    // dense visible labels are exercised separately by the performance benchmark.
    use graphtype::{Edit, Editor};
    let source = (0..1024)
        .map(|i| format!("P{i}=({},{})\n", i % 32, i / 32))
        .collect::<String>();
    let mut builder = Editor::default();
    builder
        .edit(vec![Edit::Apply { source }], false, |_, _| Ok(()))
        .unwrap();
    let mut donor = builder.current().document().clone();
    for item in donor.objects.values_mut() {
        item.label_hidden = true;
    }
    let donor = serde_json::to_value(donor).unwrap();
    let mut app = Client::start("--session", None);
    let opened = app.request(json!({"op":"open","document":donor}));
    assert_eq!(opened["ok"], true, "{opened}");
    let before = app.request(json!({"op":"inspect"}));
    assert_eq!(
        before["document"]["objects"].as_object().unwrap().len(),
        1024
    );

    let joined = app.request(json!({"op":"appendDocument","document":donor}));
    assert_eq!(joined["ok"], true, "{joined}");
    let merged = app.request(json!({"op":"inspect"}));
    assert_eq!(
        merged["document"]["objects"].as_object().unwrap().len(),
        2048
    );
    assert!(merged["document"]["objects"].get("P0_2").is_some());
    let original = &merged["document"];
    let revision = merged["revision"].clone();
    let copied = app.request(json!({"op":"copy","names":["P0"]}));
    for bad in [
        json!({"op":"append","source":"Extra=(0,0)"}),
        json!({"op":"paste","payload":copied["payload"],"offset":[0,0]}),
        json!({"op":"appendDocument","document":donor}),
        json!({"op":"apply","source":format!("{}\nExtra=(0,0)",original["source"].as_str().unwrap())}),
    ] {
        let rejected = app.request(bad);
        assert_eq!(rejected["ok"], false, "{rejected}");
        assert!(
            rejected["error"].as_str().unwrap().contains("2048"),
            "{rejected}"
        );
        let now = app.request(json!({"op":"inspect"}));
        assert_eq!(now["revision"], revision);
        assert_eq!(&now["document"], original);
    }
    assert_eq!(app.request(json!({"op":"undo"}))["ok"], true);
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        before["document"]
    );
    assert_eq!(app.request(json!({"op":"redo"}))["ok"], true);
    assert_eq!(app.request(json!({"op":"inspect"}))["document"], *original);
    assert_eq!(
        app.request(json!({"op":"open","document":original}))["ok"],
        true
    );
    assert_eq!(app.request(json!({"op":"inspect"}))["document"], *original);
    app.finish();
}

#[test]
fn numerical_session_roundtrips_derived_rows_without_persisting_samples() {
    let mut app = Client::start("--session", None);
    let source = "O=(0,0)\ncs=coords(O,-6,6,-4,4,1,1)\na=scalar(2)\nb=scalar(a+1)\nf=plot(cs,b*sin(x),-6,6)\ng=plot(cs,1/x,-6,6)";
    let start = app.request(json!({"op":"new","source":source}));
    assert_eq!(start["ok"], true, "{start}");
    let rows = |reply: &Value, name: &str| {
        reply["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .unwrap()
            .clone()
    };
    let a = rows(&start, "a");
    let b = rows(&start, "b");
    let coords = rows(&start, "cs");
    let graph = rows(&start, "f");
    assert_eq!(a["value"], 2.0);
    assert_eq!(b["value"], 3.0);
    assert_eq!(coords["coord"]["xRange"], json!([-6.0, 6.0]));
    assert_eq!(coords["coord"]["origin"], json!([0.0, 0.0]));
    assert_eq!(graph["plot"]["coordinateId"], coords["id"]);
    assert_eq!(start["document"]["objects"].as_object().unwrap().len(), 6);
    for item in start["document"]["objects"].as_object().unwrap().values() {
        assert!(
            item.get("value").is_none()
                && item.get("samples").is_none()
                && item.get("plot").is_none()
        );
    }
    let graph_id = graph["id"].as_u64().unwrap();
    assert!(start["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .any(|part| part["id"] == graph_id
            && part["body"]["strokes"]
                .as_array()
                .is_some_and(|s| !s.is_empty())));
    let changed =
        app.request(json!({"op":"apply","source":source.replace("scalar(2)","scalar(3)")}));
    assert_eq!(changed["ok"], true);
    assert_eq!(
        changed["numericUpdates"][a["id"].as_u64().unwrap().to_string()]["value"],
        3.0
    );
    assert_eq!(
        changed["numericUpdates"][b["id"].as_u64().unwrap().to_string()]["value"],
        4.0
    );
    let moved = app.request(json!({"op":"move","name":"O","x":1,"y":2}));
    assert_eq!(moved["ok"], true);
    assert_eq!(
        moved["numericUpdates"][coords["id"].as_u64().unwrap().to_string()]["coord"]["origin"],
        json!([1.0, 2.0])
    );
    let before = app.request(json!({"op":"inspect"}));
    let preview =
        app.request(json!({"op":"batch","preview":true,"edits":[{"op":"apply","source":source}]}));
    assert_eq!(preview["ok"], true);
    assert!(preview.get("numericUpdates").is_none() && preview.get("document").is_none());
    assert_eq!(preview["revision"], before["revision"]);
    let invalid = app.request(json!({"op":"apply","source":"a=scalar(2+)"}));
    assert_eq!(invalid["ok"], false);
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        before["document"]
    );
    let reopened = app.request(json!({"op":"open","document":before["document"]}));
    assert_eq!(reopened["ok"], true);
    assert_eq!(rows(&reopened, "b")["value"], 4.0);
    assert_eq!(rows(&reopened, "f")["id"], graph_id);
    let svg = app.request(json!({"op":"export","format":"svg"}));
    assert_eq!(svg["ok"], true, "{svg}");
    for format in ["pdf", "emf"] {
        let exported = app.request(json!({"op":"export","format":format}));
        assert_eq!(exported["ok"], true, "{exported}");
        assert!(exported["base64"].as_str().unwrap().len() > 128);
    }
    let tex = app.request(json!({"op":"export","format":"tikz"}));
    assert_eq!(tex["ok"], true, "{tex}");
    app.finish();
}

#[test]
fn numeric_mcp_preview_and_apply_share_the_engine() {
    let mut app = Client::start("--mcp", None);
    let parse = |v: &Value| {
        serde_json::from_str::<Value>(v["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let state = parse(&app.tool(1, "scene.inspect", json!({})));
    let source = "O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\na=scalar(2)\nf=plot(cs,if(x<0,-x,a*x),-2,2)";
    let command = |preview| json!({"revision":state["revision"],"preview":preview,"edits":[{"op":"apply","source":source}]});
    let preview = parse(&app.tool(2, "scene.apply", command(true)));
    assert_eq!(preview["source"], source);
    assert_eq!(preview["revision"], state["revision"]);
    let current = parse(&app.tool(3, "scene.inspect", json!({})));
    assert_eq!(current["source"], state["source"]);
    let commit = parse(&app.tool(4, "scene.apply", command(false)));
    assert_eq!(commit["source"], source);
    let scalar = commit["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "a")
        .unwrap();
    assert_eq!(scalar["value"], 2.0);
    let rendered = app.tool(5, "render.preview", json!({}));
    assert_eq!(rendered["isError"], false);
    assert!(rendered["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("<polyline"));
    app.finish();
}

#[test]
fn enlarged_publication_refines_plot_strokes_without_editing_document() {
    let mut app = Client::start("--session", None);
    let source = "O=(0,0)\ncs=coords(O,-6,6,-3,3,1,1)\nf=plot(cs,sin(x),-6,6)";
    let before = app.request(json!({"op":"new","source":source}));
    assert_eq!(before["ok"], true);
    let export = |app: &mut Client, width| {
        let out = app.request(json!({"op":"export","format":"svg","region":"paper","width":width}));
        assert_eq!(out["ok"], true, "{out}");
        out["svg"].as_str().unwrap().to_owned()
    };
    let normal = export(&mut app, 900);
    let enlarged = export(&mut app, 3600);
    let points = |svg: &str| {
        svg.split("<polyline ")
            .skip(1)
            .map(|part| {
                part.split_once("points=\"")
                    .unwrap()
                    .1
                    .split_once('"')
                    .unwrap()
                    .0
                    .split_whitespace()
                    .count()
            })
            .sum::<usize>()
    };
    assert!(
        points(&enlarged) > points(&normal),
        "enlargement did not refine function polyline: {} -> {}",
        points(&normal),
        points(&enlarged)
    );
    let after = app.request(json!({"op":"inspect"}));
    assert_eq!(before["document"], after["document"]);
    assert_eq!(before["revision"], after["revision"]);
    app.finish();
}
