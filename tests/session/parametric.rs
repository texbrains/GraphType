use super::*;

const CATENOID: &str = "# equal coaxial rings\nO=(0,0)\ncs=coords(O,0,4,0,0.8,4,10)\nh=slider(0.55,0.2,0.75,0.005) # retain me\nbranch=plot(cs,2*x/(exp(x)+exp(-x)),0,4)\nlevel=plot(cs,h,0,4)\nP=(12,7)\nL=curvelabel(P,branch)";

fn row<'a>(reply: &'a Value, name: &str) -> &'a Value {
    reply["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap()
}

#[test]
fn catenoid_slider_preview_commit_undo_and_reopen_share_one_transaction() {
    let mut app = Client::start("--session", None);
    let initial = app.request(json!({"op":"new","source":CATENOID}));
    assert_eq!(initial["ok"], true, "{initial}");
    assert_eq!(initial["warnings"], json!([]));
    let sid = row(&initial, "h")["id"].as_u64().unwrap();
    let branch = row(&initial, "branch")["id"].as_u64().unwrap();
    let level = row(&initial, "level")["id"].as_u64().unwrap();
    assert_eq!(
        row(&initial, "h")["slider"],
        json!({"min":0.2,"max":0.75,"step":0.005})
    );
    assert_eq!(row(&initial, "h")["value"], 0.55);
    let original = app.export();
    for value in [0.6, 0.662743419349, 0.70] {
        let preview =
            app.request(json!({"op":"setSlider","name":"h","value":value,"preview":true}));
        assert_eq!(preview["ok"], true, "{preview}");
        assert_eq!(preview["revision"], initial["revision"]);
        assert!(preview.get("document").is_none() && preview.get("textEdit").is_none());
        assert!(preview["upsert"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == level));
        assert!(
            !preview["upsert"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == branch),
            "Unrelated analytic branch was redrawn"
        );
        assert_eq!(
            app.export(),
            original,
            "Export must ignore an uncommitted drag"
        );
    }
    // Cancel restores the exact committed content. No undo step.
    let restored = app.request(json!({"op":"inspect"}));
    assert_eq!(restored["document"], initial["document"]);
    assert_eq!(restored["canUndo"], false);
    let commit = app.request(json!({"op":"setSlider","name":"h","value":0.70,"preview":false}));
    assert_eq!(commit["ok"], true, "{commit}");
    assert_eq!(
        commit["revision"].as_u64(),
        Some(initial["revision"].as_u64().unwrap() + 1)
    );
    assert_eq!(commit["numericUpdates"][sid.to_string()]["value"], 0.70);
    let snapshot = app.request(json!({"op":"inspect"}));
    let source = snapshot["document"]["source"].as_str().unwrap();
    assert!(source.contains("h=slider(0.7,0.2,0.75,0.005) # retain me"));
    assert_eq!(row(&snapshot, "h")["id"], sid);
    assert_ne!(app.export(), original);
    let bad = app.request(json!({"op":"setSlider","name":"h","value":0.8}));
    assert_eq!(bad["ok"], false);
    let after_bad = app.request(json!({"op":"inspect"}));
    assert_eq!(after_bad["document"], snapshot["document"]);
    assert_eq!(after_bad["revision"], snapshot["revision"]);
    let undone = app.request(json!({"op":"undo"}));
    assert_eq!(undone["ok"], true);
    assert_eq!(undone["canUndo"], false);
    assert_eq!(app.export(), original);
    assert_eq!(app.request(json!({"op":"redo"}))["ok"], true);
    let reopened = app.request(json!({"op":"open","document":snapshot["document"]}));
    assert_eq!(reopened["document"], snapshot["document"]);
    assert_eq!(row(&reopened, "h")["value"], 0.7);
    for format in ["svg", "pdf", "emf", "tikz"] {
        let response =
            app.request(json!({"op":"export","format":format,"region":"auto","width":1200}));
        assert_eq!(response["ok"], true, "{response}");
    }
    app.finish();
}

fn assert_native_preview(reply: &Value) {
    assert_eq!(reply["ok"], true, "{reply}");
    assert!(reply.get("svg").is_none(), "preview must not serialize SVG");
    let bounds = reply["bounds"].as_array().unwrap();
    assert_eq!(bounds.len(), 4);
    let bounds: Vec<_> = bounds.iter().map(|n| n.as_f64().unwrap()).collect();
    assert!(bounds.iter().all(|v| v.is_finite()) && bounds[0] < bounds[2] && bounds[1] < bounds[3]);
    let paths = reply["body"]["paths"].as_array().unwrap();
    assert!(!paths.is_empty());
    for path in paths {
        assert!(path["fill"].as_str().is_some_and(|c| c.starts_with('#')));
        let numbers = path["d"].as_array().unwrap();
        let numbers: Vec<_> = numbers.iter().map(|n| n.as_f64().unwrap()).collect();
        assert!(numbers.iter().all(|v| v.is_finite()));
        assert_eq!(numbers.first(), Some(&0.));
        let mut i = 0;
        while i < numbers.len() {
            i += match numbers[i] {
                0. | 1. => 3,
                2. => 5,
                3. => 7,
                4. => 1,
                code => panic!("Unexpected path opcode {code}"),
            };
        }
        assert_eq!(i, numbers.len());
    }
}

#[test]
fn curve_editor_metadata_linked_label_and_preview_are_consistent() {
    let mut app = Client::start("--session", None);
    let source="O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\na=slider(2,1,3,0.1)\nc=parametric(cs,a*cos(t),sin(t),0,6.283185307179586)\nr=polar(cs,1+cos(theta),0,6.283185307179586)\nP=(0,5)\nL=curvelabel(P,c)";
    let start = app.request(json!({"op":"new","source":source}));
    assert_eq!(start["ok"], true, "{start}");
    assert_eq!(start["warnings"], json!([]), "{start}");
    let cid = row(&start, "c")["id"].as_u64().unwrap();
    let lid = row(&start, "L")["id"].as_u64().unwrap();
    assert_eq!(
        row(&start, "c")["plot"]["expressions"],
        json!(["a*cos(t)", "sin(t)"])
    );
    assert_eq!(
        row(&start, "r")["plot"]["expressions"],
        json!(["1+cos(theta)"])
    );
    assert_eq!(row(&start, "L")["curveLabel"]["curveId"], cid);
    let before = app.export();
    let generated=app.request(json!({"op":"curvePreview","kind":"parametric","name":"c","expressions":["a*cos(t)","sin(t)"]}));
    assert_native_preview(&generated);
    assert_eq!(generated["latex"], row(&start, "c")["plot"]["latex"]);
    let linked = start["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .find(|part| part["id"] == lid && part["layer"] == 3)
        .unwrap();
    assert_eq!(
        generated["body"], linked["body"],
        "native preview must exactly equal canvas paths"
    );
    assert_eq!(generated["revision"], start["revision"]);
    let bad_preview = app.request(
        json!({"op":"curvePreview","kind":"parametric","name":"c","expressions":["cos(","1"]}),
    );
    assert_eq!(bad_preview["ok"], false);
    let inspect = app.request(json!({"op":"inspect"}));
    assert_eq!(inspect["document"], start["document"]);
    assert_eq!(inspect["revision"], start["revision"]);
    assert_eq!(
        inspect["serial"].as_u64().unwrap(),
        start["serial"].as_u64().unwrap() + 1
    );
    assert_eq!(inspect["canUndo"], start["canUndo"]);
    assert_eq!(inspect["canRedo"], start["canRedo"]);
    let update=app.request(json!({"op":"setCurve","name":"c","expressions":["a*cos(t)","2*sin(t)"],"domain":[0,std::f64::consts::TAU]}));
    assert_eq!(update["ok"], true, "{update}");
    assert_eq!(
        update["numericUpdates"][cid.to_string()]["plot"]["expressions"],
        json!(["a*cos(t)", "2*sin(t)"])
    );
    assert_ne!(
        update["numericUpdates"][cid.to_string()]["plot"]["latex"],
        row(&start, "c")["plot"]["latex"]
    );
    assert!(
        update["upsert"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == lid && r.get("body").is_some()),
        "Linked formula must update its actual ink"
    );
    assert_ne!(app.export(), before);
    let snapshot = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&snapshot, "c")["id"], cid);
    assert_eq!(row(&snapshot, "L")["id"], lid);
    let invalid = app.request(
        json!({"op":"setCurve","name":"c","expressions":["sin(t)","broken+"],"domain":[0,1]}),
    );
    assert_eq!(invalid["ok"], false);
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        snapshot["document"]
    );
    let clip = app.request(json!({"op":"copy","names":["L"]}));
    let pasted = app.request(json!({"op":"paste","payload":clip["payload"],"offset":[10,0]}));
    assert_eq!(pasted["ok"], true, "{pasted}");
    let copied = app.request(json!({"op":"inspect"}));
    let copy_name = pasted["pasted"][0].as_str().unwrap();
    let copied_label = row(&copied, copy_name);
    assert_ne!(copied_label["curveLabel"]["curveId"], cid);
    let renamed = app.request(json!({"op":"rename","name":"c","to":"ell"}));
    assert_eq!(renamed["ok"], true, "{renamed}");
    let reopened = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&reopened, "ell")["id"], cid);
    assert_eq!(row(&reopened, "L")["curveLabel"]["curveId"], cid);
    assert!(reopened["document"]["source"]
        .as_str()
        .unwrap()
        .contains("L=curvelabel(P,ell)"));
    app.finish();
}

#[test]
fn mcp_slider_and_curve_edits_expose_the_same_state() {
    let mut app = Client::start("--mcp", None);
    let parse = |v: &Value| {
        serde_json::from_str::<Value>(v["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let initial = parse(&app.tool(1, "scene.inspect", json!({})));
    let first = parse(&app.tool(
        2,
        "scene.apply",
        json!({"revision":initial["revision"],"preview":false,
        "edits":[{"op":"apply","source":CATENOID}]}),
    ));
    let revision = first["revision"].clone();
    let edit = json!({"op":"setSlider","name":"h","value":0.7});
    let preview = parse(&app.tool(
        3,
        "scene.apply",
        json!({"revision":revision,"preview":true,"edits":[edit.clone()]}),
    ));
    assert_eq!(row(&preview, "h")["value"], 0.7);
    assert_eq!(preview["revision"], revision);
    let unchanged = parse(&app.tool(4, "scene.inspect", json!({})));
    assert_eq!(row(&unchanged, "h")["value"], 0.55);
    let applied = parse(&app.tool(
        5,
        "scene.apply",
        json!({"revision":revision,"preview":false,
       "edits":[edit,{"op":"setCurve","name":"level","expressions":["h+0.01"],"domain":[0,4]}]}),
    ));
    assert_eq!(row(&applied, "h")["value"], 0.7);
    assert_eq!(
        row(&applied, "level")["plot"]["expressions"],
        json!(["h+0.01"])
    );
    assert!(applied["revision"].as_u64().unwrap() > revision.as_u64().unwrap());
    app.finish();
}

#[test]
fn named_function_native_preview_obeys_font_and_never_mutates_history() {
    let mut app = Client::start("--session", None);
    let start = app
        .request(json!({"op":"new","source":"A=(0,0)\na=scalar(2)\nf=function(x,a*x^2+sqrt(x))"}));
    assert_eq!(start["ok"], true, "{start}");
    let request =
        json!({"op":"curvePreview","kind":"function","name":"f","expressions":["a*x^2+sqrt(x)"]});
    let cm = app.request(&request);
    assert_native_preview(&cm);
    assert_eq!(cm["latex"], row(&start, "f")["function"]["latex"]);
    for invalid in [
        json!({"op":"curvePreview","kind":"function","name":"sin","expressions":["x"]}),
        json!({"op":"curvePreview","kind":"function","name":"f","expressions":["g(x)"]}),
        json!({"op":"curvePreview","kind":"polar","name":"r","expressions":["x"]}),
        json!({"op":"curvePreview","kind":"function","name":"f","expressions":[format!("{}x{}","sqrt(".repeat(40),")".repeat(40))]}),
    ] {
        let bad = app.request(invalid);
        assert_eq!(bad["ok"], false, "{bad}");
        assert!(bad.get("body").is_none());
    }
    // Preview requests do not advance the retained display-list serial.
    let switched = app.request(json!({"op":"mathFont","font":"times"}));
    assert_eq!(switched["ok"], true, "{switched}");
    assert_eq!(switched["base"], start["serial"]);
    let times = app.request(&request);
    assert_native_preview(&times);
    assert_eq!(times["latex"], cm["latex"]);
    assert_ne!(
        times["body"], cm["body"],
        "document math font must affect native outlines"
    );
    for field in ["revision", "canUndo", "canRedo"] {
        assert_eq!(times[field], switched[field]);
    }
    let undo = app.request(json!({"op":"undo"}));
    assert_eq!(undo["ok"], true);
    assert_eq!(undo["base"], switched["serial"]);
    let restored = app.request(&request);
    assert_native_preview(&restored);
    assert_eq!(restored["body"], cm["body"]);
    let inspect = app.request(json!({"op":"inspect"}));
    assert_eq!(inspect["document"], start["document"]);
    assert_eq!(inspect["canRedo"], true);
    assert_eq!(inspect["revision"], undo["revision"]);
    app.finish();
}

#[test]
fn plane_curves_classify_and_edit_with_native_preview_and_publication() {
    let mut app = Client::start("--session", None);
    let source = "O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\na=slider(1,-1,1,1)\nc=conic(cs,1,0,a,0,0,-1) # preserve\ng=implicit(cs,x^2+y^2-4)\nP=(0,5)\nL=curvelabel(P,c)";
    let start = app.request(json!({"op":"new","source":source}));
    assert_eq!(start["ok"], true, "{start}");
    assert_eq!(start["warnings"], json!([]), "{start}");
    let cid = row(&start, "c")["id"].as_u64().unwrap();
    let gid = row(&start, "g")["id"].as_u64().unwrap();
    assert_eq!(row(&start, "c")["plot"]["class"], "ellipse");
    let original = app.export();
    for (value, class) in [(0., "parallel_lines"), (-1., "hyperbola"), (1., "ellipse")] {
        let result = app.request(json!({"op":"setSlider","name":"a","value":value}));
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(
            result["numericUpdates"][cid.to_string()]["plot"]["class"],
            class
        );
        assert_eq!(result["warnings"], json!([]));
        assert!(
            !result["upsert"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == gid),
            "independent contour updated"
        );
    }
    assert_eq!(app.export(), original);
    let original = app.request(json!({"op":"inspect"}));
    let preview = app.request(json!({"op":"curvePreview","kind":"conic","name":"c","expressions":["1","0","a","0","0","-1"]}));
    assert_native_preview(&preview);
    assert_eq!(preview["latex"], row(&original, "c")["plot"]["latex"]);
    let preview = app.request(
        json!({"op":"curvePreview","kind":"implicit","name":"g","expressions":["x^2+y^2-4"]}),
    );
    assert_native_preview(&preview);
    assert_eq!(preview["latex"], row(&original, "g")["plot"]["latex"]);
    let changed = app
        .request(json!({"op":"setPlaneCurve","name":"c","expressions":["1","0","a","0","0","-2"]}));
    assert_eq!(changed["ok"], true, "{changed}");
    let snapshot = app.request(json!({"op":"inspect"}));
    assert!(snapshot["document"]["source"]
        .as_str()
        .unwrap()
        .contains("c=conic(cs,1,0,a,0,0,-2) # preserve"));
    assert_eq!(row(&snapshot, "c")["id"], cid);
    let invalid = app.request(json!({"op":"setPlaneCurve","name":"g","expressions":["z+1"]}));
    assert_eq!(invalid["ok"], false);
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        snapshot["document"]
    );
    let reopened = app.request(json!({"op":"open","document":snapshot["document"]}));
    assert_eq!(reopened["document"], snapshot["document"]);
    for format in ["svg", "pdf", "emf", "tikz"] {
        let result =
            app.request(json!({"op":"export","format":format,"region":"auto","width":1000}));
        assert_eq!(result["ok"], true, "{result}");
    }
    app.finish();
}

#[test]
fn implicit_domain_and_degenerate_loci_cannot_silently_publish_as_valid() {
    let mut app = Client::start("--session", None);
    for (expression, publish, strokes) in [
        ("x^2+y^2-4", true, 1),
        ("x^2-y^2-1", true, 2),
        ("x*y", true, 4),
        ("(x^2+y^2)^2-4*(x^2-y^2)", true, 2),
        ("((x-2)^2+y^2-1)*((x+2)^2+y^2-1)", true, 2),
        ("1/x-y", true, 2),
        ("sqrt(x)-y", true, 1),
        ("x^2+y^2", false, 0),
        ("(x^2+y^2-1)^2", false, 0),
        ("0", false, 0),
        ("1", true, 0),
    ] {
        let source = format!("O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\ng=implicit(cs,{expression})");
        let result = app.request(json!({"op":"new","source":source}));
        assert_eq!(result["ok"], true, "{expression}");
        let id = row(&result, "g")["id"].as_u64().unwrap();
        let paths = result["upsert"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["id"] == id)
            .filter_map(|p| p["body"]["strokes"].as_array())
            .flatten()
            .collect::<Vec<_>>();
        assert_eq!(paths.len(), strokes, "{expression}");
        if expression == "1/x-y" {
            for path in paths {
                let points = path.as_array().unwrap();
                let sign = points[0][0].as_f64().unwrap().is_sign_positive();
                assert!(points
                    .iter()
                    .all(|p| p[0].as_f64().unwrap().is_sign_positive() == sign));
            }
        }
        let exported = app.request(json!({"op":"export","format":"svg"}));
        assert_eq!(exported["ok"], publish, "{expression}: {exported}");
        if !publish {
            assert!(result["geometryDiagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["code"] == "implicit_unresolved"));
        }
    }
    app.finish();
}

#[test]
fn implicit_named_functions_local_axes_and_budget_are_distinct() {
    let mut app = Client::start("--session", None);
    let source="O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\ny=scalar(12)\nf=function(x,x^2+y-12)\ng=implicit(cs,f(x)+f(y)-4)";
    let start = app.request(json!({"op":"new","source":source}));
    assert_eq!(start["ok"], true, "{start}");
    assert_eq!(start["warnings"], json!([]));
    let g = row(&start, "g");
    assert_eq!(g["plot"]["expressions"], json!(["f(x)+f(y)-4"]));
    let id = g["id"].as_u64().unwrap();
    let paths = start["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["id"] == id)
        .filter_map(|p| p["body"]["strokes"].as_array())
        .flatten()
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 1);
    let changed = app.request(
        json!({"op":"setPlaneCurve","name":"g","expressions":["sin(100000*x)*sin(100000*y)"]}),
    );
    assert_eq!(changed["ok"], true);
    assert!(changed["geometryDiagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == "plot_budget"));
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
fn mcp_plane_curve_edit_uses_shared_schema_and_transaction() {
    let mut app = Client::start("--mcp", None);
    let parse = |v: &Value| {
        serde_json::from_str::<Value>(v["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let initial = parse(&app.tool(1, "scene.inspect", json!({})));
    let first=parse(&app.tool(2,"scene.apply",json!({"revision":initial["revision"],"preview":false,
        "edits":[{"op":"apply","source":"O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\ng=conic(cs,1,0,1,0,0,-1)"}]})));
    assert_eq!(row(&first, "g")["plot"]["class"], "ellipse");
    let next = parse(&app.tool(
        3,
        "scene.apply",
        json!({"revision":first["revision"],"preview":false,
        "edits":[{"op":"setPlaneCurve","name":"g","expressions":["1","0","-1","0","0","-1"]}]}),
    ));
    assert_eq!(row(&next, "g")["plot"]["class"], "hyperbola");
    app.finish();
}
