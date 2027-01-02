use super::*;
fn row<'a>(v: &'a Value, n: &str) -> &'a Value {
    v["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == n)
        .unwrap()
}
#[test]
fn regions_native_holes_and_publication_transaction() {
    let mut app = Client::start("--session", None);
    let start=app.request(json!({"op":"new","source":"O=(0,0)\nA=(4,0)\nB=(2,0)\nc=circle(O,A)\nd=circle(O,B)\nr=region(c,d) # ring\nZ=(9,0)"}));
    assert_eq!(start["ok"], true, "{start}");
    let info = &row(&start, "r")["regionInfo"];
    assert_eq!(info["holes"], 1);
    let id = row(&start, "r")["id"].as_u64().unwrap();
    let part = start["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap();
    assert_eq!(part["body"]["region"], true);
    assert_eq!(part["layer"], 0);
    assert_eq!(part["body"]["fill"], "#d9e6fb");
    assert_eq!(
        app.request(json!({"op":"style","name":"r","fill":"#abcdef"}))["ok"],
        true
    );
    for format in ["svg", "svg-text", "svg-embedded", "pdf", "emf", "tikz"] {
        let e = app.request(json!({"op":"export","format":format}));
        assert_eq!(e["ok"], true, "{format}: {e}");
        if format == "svg" {
            assert!(e["svg"].as_str().unwrap().contains("fill-rule=\"nonzero\""));
        }
        if format == "tikz" {
            assert!(e["tikz"].as_str().unwrap().contains(" -- cycle ("));
        }
    }
    let unaffected = app.request(json!({"op":"move","name":"Z","x":8,"y":0}));
    assert!(unaffected["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["id"] != id));
    let moved = app.request(json!({"op":"move","name":"B","x":1,"y":0}));
    assert!(moved["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == id));
    let changed = app.request(json!({"op":"setRegion","name":"r","definition":"union(c,d)"}));
    assert_eq!(changed["ok"], true);
    let inspect = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&inspect, "r")["id"], id);
    assert_eq!(row(&inspect, "r")["regionInfo"]["holes"], 0);
    assert!(inspect["document"]["source"]
        .as_str()
        .unwrap()
        .contains("r=union(c,d) # ring"));
    let doc = inspect["document"].clone();
    assert_eq!(
        app.request(json!({"op":"open","document":doc}))["document"],
        doc
    );
    let copy = app.request(json!({"op":"copy","names":["r"]}));
    assert_eq!(
        app.request(json!({"op":"paste","payload":copy["payload"],"offset":[2,3]}))["ok"],
        true
    );
    app.finish();
}
#[test]
fn region_failure_and_empty_are_not_confused() {
    let mut app = Client::start("--session", None);
    let s = "O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\na=slider(1,0,1,1)\nr=inequality(cs,x^2+y^2-a,lt)";
    let start = app.request(json!({"op":"new","source":s}));
    assert_eq!(start["ok"], true);
    let empty = app.request(json!({"op":"setSlider","name":"a","value":0}));
    assert!(empty["geometryDiagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == "region_empty"));
    assert_eq!(
        app.request(json!({"op":"export","format":"svg"}))["ok"],
        true
    );
    let bad =
        app.request(json!({"op":"setRegion","name":"r","definition":"inequality(cs,sqrt(-1),le)"}));
    assert_eq!(bad["ok"], true);
    assert!(bad["geometryDiagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == "region_domain"));
    assert_eq!(
        app.request(json!({"op":"export","format":"svg"}))["ok"],
        false
    );
    app.request(json!({"op":"undo"}));
    assert_eq!(
        app.request(json!({"op":"export","format":"svg"}))["ok"],
        true
    );
    app.finish();
}
#[test]
fn mcp_region_edit_and_metadata() {
    let mut app = Client::start("--mcp", None);
    let parse = |v: &Value| {
        serde_json::from_str::<Value>(v["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let initial = parse(&app.tool(1, "scene.inspect", json!({})));
    let first=parse(&app.tool(2,"scene.apply",json!({"revision":initial["revision"],"preview":false,"edits":[{"op":"apply","source":"O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\nr=inequality(cs,x,le)"}]})));
    let next=parse(&app.tool(3,"scene.apply",json!({"revision":first["revision"],"preview":false,"edits":[{"op":"setRegion","name":"r","definition":"inequality(cs,x,lt)"}]})));
    assert_eq!(row(&next, "r")["regionInfo"]["form"]["relation"], "lt");
    app.finish();
}

#[test]
fn mcp_explicit_no_fill_and_uncertain_region_gate() {
    let mut app = Client::start("--mcp", None);
    let parse = |r: Value| {
        assert_eq!(r["isError"], false, "{r}");
        serde_json::from_str::<Value>(r["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let first=parse(app.tool(1,"scene.apply",json!({"revision":0,"preview":false,"edits":[{"op":"apply","source":"O=(0,0)\nA=(2,0)\nc=circle(O,A)\nr=region(c)"}]})));
    let old = app.tool(2, "render.preview", json!({}));
    assert!(old["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("#d9e6fb"));
    let red=parse(app.tool(3,"scene.apply",json!({"revision":first["revision"],"preview":false,"edits":[{"op":"style","name":"r","fill":"#ff0000"}]})));
    let none=parse(app.tool(4,"scene.apply",json!({"revision":red["revision"],"preview":false,"edits":[{"op":"style","name":"r","fill":"none"}]})));
    assert_eq!(row(&none, "r")["fill"], "none");
    let svg = app.tool(5, "render.preview", json!({}));
    assert_eq!(svg["isError"], false);
    let svg = svg["content"][0]["text"].as_str().unwrap();
    assert!(!svg.contains("#d9e6fb") && !svg.contains("#ff0000"));
    let bad=parse(app.tool(6,"scene.apply",json!({"revision":none["revision"],"preview":false,"edits":[{"op":"apply","source":"O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\nr=inequality(cs,min(abs(x)-0.03125,abs(x-0.102)-0.001),le)"}]})));
    // The current bounded sampler cannot honestly publish the hidden strip.
    assert!(!bad["publicationError"].is_null());
    assert_eq!(app.tool(7, "render.preview", json!({}))["isError"], true);
    app.finish();
}

#[test]
fn direct_drawing_mcp_preview_and_commit_share_engine_and_publication() {
    let mut app = Client::start("--mcp", None);
    let parse = |r: Value| {
        assert_eq!(r["isError"], false, "{r}");
        serde_json::from_str::<Value>(r["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let command =
        json!({"op":"draw","mode":"circle","points":[{"position":[0,0]},{"position":[3,0]}]});
    let preview = parse(app.tool(
        1,
        "scene.apply",
        json!({"revision":0,"preview":true,"edits":[command]}),
    ));
    assert_eq!(preview["revision"], 0);
    let state = parse(app.tool(2, "scene.inspect", json!({})));
    assert_eq!(state["objects"].as_array().unwrap().len(), 0);
    let result = parse(app.tool(
        3,
        "scene.apply",
        json!({"revision":0,"preview":false,"edits":[command]}),
    ));
    assert_eq!(row(&result, "N")["autoHelper"], true);
    assert_eq!(row(&result, "N1")["autoHelper"], true);
    assert_eq!(result["revision"], 1);
    assert_eq!(app.tool(4, "render.preview", json!({}))["isError"], false);
    app.finish();
}

#[test]
fn du1b_drawing_preview_does_not_emit_frame_or_consume_revision_and_annotations_are_atomic() {
    let mut app = Client::start("--session", None);
    let start =
        app.request(json!({"op":"new","source":"A=(0,0)\nB=(4,0)\nC=(0,3)\nt=triangle(A,B,C)"}));
    let id = start["document"]["objects"]["t"]["id"].clone();
    let command = json!({"op":"draw","mode":"perpendicular","points":[{"id":id,"side":0},{"position":[2,2]}]});
    let preview =
        app.request(json!({"op":"drawPreview","revision":start["revision"],"edit":command}));
    assert_eq!(preview["ok"], true, "{preview}");
    assert_eq!(preview["ghost"]["kind"], "line");
    assert!(preview.get("serial").is_none());
    assert_eq!(preview["revision"], start["revision"]);
    assert!(app.request(json!({"op":"drawPreview","revision":999,"edit":command}))["ok"] == false);
    let commit = app.request(command);
    assert_eq!(commit["ok"], true);
    assert_eq!(
        commit["serial"].as_i64().unwrap(),
        start["serial"].as_i64().unwrap() + 1
    );
    let before = app.request(json!({"op":"inspect"}));
    let bad = app.request(
        json!({"op":"draw","mode":"formula","points":[{"position":[2,2]}],"content":"\\frac{"}),
    );
    assert_eq!(bad["ok"], false, "{bad}");
    let same = app.request(json!({"op":"inspect"}));
    assert_eq!(same["document"], before["document"]);
    assert_eq!(same["revision"], before["revision"]);
    let good = app.request(
        json!({"op":"draw","mode":"formula","points":[{"position":[2,2]}],"content":"x^2"}),
    );
    assert_eq!(good["ok"], true, "{good}");
    for format in ["svg", "svg-text", "svg-embedded", "pdf", "emf", "tikz"] {
        assert_eq!(
            app.request(json!({"op":"export","format":format}))["ok"],
            true,
            "{format}"
        );
    }
    app.finish();
}

#[test]
fn du2_helper_preview_and_selection_construction_use_same_mcp_transaction() {
    let parse = |reply: Value| -> Value {
        assert_eq!(reply["isError"], false, "{reply}");
        serde_json::from_str(reply["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let mut app = Client::start("--mcp", None);
    let state = parse(app.tool(1, "scene.inspect", json!({})));
    let r=parse(app.tool(2,"scene.apply",json!({"revision":state["revision"],"preview":false,"edits":[{"op":"draw","mode":"segment","points":[{"position":[0,0]},{"position":[4,0]}]}]})));
    let sid = row(&r, "s")["id"].clone();
    let deps = parse(app.tool(3, "scene.dependencies", json!({"name":"s"})));
    assert_eq!(deps["inputs"], json!(["N", "N1"]));
    assert_eq!(deps["helpers"], json!(["N", "N1"]));
    let preview=parse(app.tool(4,"scene.apply",json!({"revision":r["revision"],"preview":true,"edits":[{"op":"construct","mode":"pointon","ids":[sid],"parameters":[0.5]}]})));
    assert_eq!(preview["revision"], r["revision"]);
    assert!(preview["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["kind"] == "pointon"));
    let next=parse(app.tool(5,"scene.apply",json!({"revision":r["revision"],"preview":false,"edits":[{"op":"apply","source":"N = (0, 0)\nN1 = (4, 0)"}]})));
    let helpers = parse(app.tool(6, "scene.helperPreview", json!({})));
    assert_eq!(helpers["helpers"], json!(["N", "N1"]));
    assert_eq!(helpers["revision"], next["revision"]);
    let cleaned=parse(app.tool(7,"scene.apply",json!({"revision":next["revision"],"preview":false,"edits":[{"op":"cleanupHelpers","names":["N","N1"]}]})));
    assert_eq!(cleaned["objects"].as_array().unwrap().len(), 0);
    app.finish();
}
