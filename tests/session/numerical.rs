use super::*;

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
#[test]
fn tangent_poles_propagate_through_session_and_block_incomplete_export() {
    let mut app = Client::start("--session", Some("en"));
    let source = "O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\na=scalar(tan(5*pi/2))\nb=scalar(a/1e16)\nf=plot(cs,b,-2,2)\ng=plot(cs,tan(7*pi/2)/1e16,-2,2)\nc=scalar(tan(1e100))\nd=scalar(tan(pi/2+1e-10))";
    let bad = app.request(json!({"op":"new","source":source}));
    assert_eq!(bad["ok"], true, "{bad}");
    let row = |reply: &Value, name: &str| {
        reply["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .unwrap()
            .clone()
    };
    assert!(row(&bad, "a")["value"].is_null());
    assert!(row(&bad, "b")["value"].is_null());
    assert_eq!(row(&bad, "f")["plot"]["defined"], false);
    assert!(row(&bad, "c")["value"].is_null());
    assert!(row(&bad, "d")["value"].is_number());
    let diag = bad["geometryDiagnostics"].as_array().unwrap();
    assert!(
        diag.iter()
            .any(|d| d["objectId"] == row(&bad, "a")["id"] && d["code"] == "domain"),
        "{diag:?}"
    );
    assert!(
        diag.iter()
            .any(|d| d["objectId"] == row(&bad, "c")["id"] && d["code"] == "precision"),
        "{diag:?}"
    );
    for name in ["f", "g"] {
        let id = row(&bad, name)["id"].clone();
        assert!(!bad["upsert"]
            .as_array()
            .unwrap()
            .iter()
            .any(|part| part["id"] == id
                && part["body"]["strokes"]
                    .as_array()
                    .is_some_and(|s| !s.is_empty())));
    }
    for format in ["svg", "pdf", "emf", "tikz"] {
        assert_eq!(
            app.request(json!({"op":"export","format":format}))["ok"],
            false,
            "{format}"
        );
    }
    let repaired = source
        .replace("tan(5*pi/2)", "tan(5*pi/2+1e-10)")
        .replace("tan(7*pi/2)", "tan(7*pi/2-1e-10)")
        .replace("tan(1e100)", "tan(1e10)");
    let good = app.request(json!({"op":"apply","source":repaired}));
    assert_eq!(good["ok"], true, "{good}");
    assert!(good["geometryDiagnostics"].as_array().unwrap().is_empty());
    assert_eq!(
        app.request(json!({"op":"export","format":"svg"}))["ok"],
        true
    );
    app.finish();
}
