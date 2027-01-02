use super::*;

fn row<'a>(value: &'a Value, name: &str) -> &'a Value {
    value["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap()
}
const SOURCE:&str="A=(0,0)\nB=(0,4)\nC=(4,4)\nD=(4,0)\nE=(5,0)\np=path(A,cubic(B,C,D),line(E),quad(C,A),close) # mixed\nq=bezier(A,B,D)\nZ=(8,8)";

#[test]
fn actual_native_curves_export_and_history() {
    let mut app = Client::start("--session", None);
    let start = app.request(json!({"op":"new","source":SOURCE}));
    assert_eq!(start["ok"], true, "{start}");
    assert_eq!(start["warnings"], json!([]));
    let p = row(&start, "p");
    let id = p["id"].as_u64().unwrap();
    assert_eq!(p["pathInfo"]["segments"], json!(["cubic", "line", "quad"]));
    assert_eq!(p["pathInfo"]["closed"], true);
    let path = start["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == id)
        .unwrap()["body"]["path"]
        .as_array()
        .unwrap();
    assert_eq!(path.len(), 3 + 7 + 3 + 5 + 1);
    for (i, op) in [(0, 0), (3, 3), (10, 1), (13, 2), (18, 4)] {
        assert_eq!(path[i].as_f64(), Some(op as f64));
    }
    let svg = app.export();
    let native = svg
        .split('<')
        .find(|s| s.starts_with("path d=") && s.contains("fill-rule=\"nonzero\""))
        .unwrap();
    assert!(native.contains("C") && native.contains("Q") && native.contains("Z "));
    let style = app.request(json!({"op":"style","name":"p","fill":"#abcdef","dash":"dashed"}));
    assert_eq!(style["ok"], true);
    for format in ["svg", "svg-text", "svg-embedded", "pdf", "emf", "tikz"] {
        let result = app.request(json!({"op":"export","format":format}));
        assert_eq!(result["ok"], true, "{format}: {result}");
        if format == "tikz" {
            let tikz = result["tikz"].as_str().unwrap();
            assert!(tikz.contains(".. controls ") && tikz.contains(" -- cycle"));
        }
    }
    let unrelated = app.request(json!({"op":"move","name":"Z","x":9,"y":8}));
    assert!(unrelated["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .all(|n| n["id"] != id));
    let moved = app.request(json!({"op":"move","name":"B","x":1,"y":4}));
    assert!(moved["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["id"] == id && n["body"]["path"].is_array()));
    let old = app.export();
    let changed = app
        .request(json!({"op":"setPath","name":"p","definition":"path(A,quad(B,D),line(E),close)"}));
    assert_eq!(changed["ok"], true, "{changed}");
    assert_ne!(app.export(), old);
    let snapshot = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&snapshot, "p")["id"], id);
    assert!(snapshot["document"]["source"]
        .as_str()
        .unwrap()
        .contains("p=path(A,quad(B,D),line(E),close) # mixed"));
    assert_eq!(app.request(json!({"op":"undo"}))["ok"], true);
    assert_eq!(app.export(), old);
    let doc = app.request(json!({"op":"inspect"}))["document"].clone();
    assert_eq!(
        app.request(json!({"op":"open","document":doc}))["document"],
        doc
    );
    assert_eq!(app.export(), old);
    let copy = app.request(json!({"op":"copy","names":["p"]}));
    assert_eq!(copy["ok"], true);
    let paste = app.request(json!({"op":"paste","payload":copy["payload"],"offset":[2,3]}));
    assert_eq!(paste["ok"], true, "{paste}");
    let snapshot = app.request(json!({"op":"inspect"}));
    let copy = row(&snapshot, "p_2");
    assert_eq!(
        copy["pathInfo"]["segments"],
        json!(["cubic", "line", "quad"])
    );
    assert_ne!(copy["inputs"], p["inputs"]);
    app.finish();
}

#[test]
fn undefined_path_blocks_publication_and_recovers() {
    let mut app = Client::start("--session", None);
    let start=app.request(json!({"op":"new","source":"A=(0,0)\nB=(2,0)\na=slider(1,0,1,1)\nC=point(0,1/a)\np=polygon(A,B,C)"}));
    assert_eq!(start["ok"], true);
    let bad = app.request(json!({"op":"setSlider","name":"a","value":0}));
    assert_eq!(bad["ok"], true);
    assert!(bad["geometryDiagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == "path_undefined"));
    assert_eq!(
        app.request(json!({"op":"export","format":"svg"}))["ok"],
        false
    );
    assert_eq!(
        app.request(json!({"op":"setSlider","name":"a","value":1}))["ok"],
        true
    );
    assert_eq!(
        app.request(json!({"op":"export","format":"svg"}))["ok"],
        true
    );
    app.finish();
}

#[test]
fn mcp_path_edits_are_atomic() {
    let mut app = Client::start("--mcp", None);
    let parse = |v: &Value| {
        serde_json::from_str::<Value>(v["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let initial = parse(&app.tool(1, "scene.inspect", json!({})));
    let first=parse(&app.tool(2,"scene.apply",json!({"revision":initial["revision"],"preview":false,"edits":[{"op":"apply","source":SOURCE}]})));
    let next=parse(&app.tool(3,"scene.apply",json!({"revision":first["revision"],"preview":false,"edits":[{"op":"setPath","name":"p","definition":"path(A,quad(B,D),line(E),close)"}]})));
    assert_eq!(
        row(&next, "p")["pathInfo"]["segments"],
        json!(["quad", "line"])
    );
    app.finish();
}
