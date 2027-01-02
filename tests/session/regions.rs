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
