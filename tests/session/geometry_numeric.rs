use super::*;

fn row(reply: &Value, name: &str) -> Value {
    reply["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap()
        .clone()
}

#[test]
fn geometric_values_drive_points_and_plots_through_one_transaction() {
    let mut app = Client::start("--session", None);
    let source = "A=(0,0)\nB=(3,4)\ns=segment(A,B)\nL=length(s)\nT=scalar(2*L) # retain\nP=point(L,T/4) # retain point\nedge=segment(A,P)\nm=measure(s)\ncs=coords(A,-2,2,-8,8,1,1)\ng=plot(cs,L*sin(x),-2,2)";
    let first = app.request(json!({"op":"new","source":source}));
    assert_eq!(first["ok"], true, "{first}");
    let l = row(&first, "L");
    let p = row(&first, "P");
    assert_eq!(l["value"], 5.0);
    assert_eq!(l["geometryValue"]["accessor"], "length");
    assert_eq!(l["geometryValue"]["target"], row(&first, "s")["id"]);
    assert_eq!(p["kind"], "expressionpoint");
    assert_eq!(p["measure"], json!([5., 2.5]));
    assert_eq!(p["pointExpression"]["defined"], true);
    assert_eq!(points(&first)["P"]["free"], false);
    assert!(row(&first, "s")["numericQueries"]
        .as_array()
        .unwrap()
        .contains(&json!("length")));
    let original = app.export();
    let move_b = app.request(json!({"op":"move","name":"B","x":6,"y":8}));
    assert_eq!(move_b["ok"], true, "{move_b}");
    assert_eq!(
        move_b["numericUpdates"][l["id"].as_u64().unwrap().to_string()]["value"],
        10.0
    );
    let after = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&after, "P")["measure"], json!([10., 5.]));
    assert_ne!(app.export(), original);

    let styled = app.request(json!({"op":"style","name":"m","unit":"cm","precision":0}));
    assert_eq!(styled["ok"], true, "{styled}");
    let readback = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&readback, "L")["value"], 10.0);
    assert_eq!(row(&readback, "P")["measure"], json!([10., 5.]));

    let changed = app.request(json!({"op":"setScalar","name":"T","expression":"3*L"}));
    assert_eq!(changed["ok"], true, "{changed}");
    let changed =
        app.request(json!({"op":"setExpressionPoint","name":"P","expressions":["L/2","T/3"]}));
    assert_eq!(changed["ok"], true, "{changed}");
    let confirm = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&confirm, "P")["measure"], json!([5., 10.]));
    assert_eq!(row(&confirm, "P")["id"], p["id"]);
    assert!(confirm["document"]["source"]
        .as_str()
        .unwrap()
        .contains("# retain point"));
    assert!(confirm["document"]["source"]
        .as_str()
        .unwrap()
        .contains("# retain"));
    for command in [
        json!({"op":"move","name":"P","x":0,"y":0}),
        json!({"op":"translate","names":["edge"],"delta":[2,2]}),
        json!({"op":"setExpressionPoint","name":"P","expressions":["x","0"]}),
    ] {
        let bad = app.request(command);
        assert_eq!(bad["ok"], false, "{bad}");
        assert_eq!(
            app.request(json!({"op":"inspect"}))["document"],
            confirm["document"]
        );
    }

    let copy = app.request(json!({"op":"copy","names":["P"]}));
    assert_eq!(copy["ok"], true, "{copy}");
    let pasted = app.request(json!({"op":"paste","payload":copy["payload"],"offset":[2,3]}));
    assert_eq!(pasted["ok"], true, "{pasted}");
    assert_eq!(pasted["pasteInPlace"], true);
    assert_eq!(pasted["appliedOffset"], json!([0., 0.]));
    let new_name = pasted["pasted"][0].as_str().unwrap();
    let all = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&all, new_name)["measure"], row(&all, "P")["measure"]);
    assert_ne!(row(&all, new_name)["id"], p["id"]);
    assert_eq!(app.request(json!({"op":"undo"}))["ok"], true);
    assert_eq!(
        app.request(json!({"op":"inspect"}))["document"],
        confirm["document"]
    );
    let reopen = app.request(json!({"op":"open","document":confirm["document"]}));
    assert_eq!(reopen["ok"], true);
    assert_eq!(row(&reopen, "P")["measure"], json!([5., 10.]));
    app.finish();
}

#[test]
fn invalid_hidden_expression_point_cannot_silently_publish_visible_descendants() {
    let mut app = Client::start("--session", None);
    let source = "A=(0,0)\nB=(2,0)\ns=segment(A,B)\nL=length(s)\nP=point(1/L,1)\nedge=segment(A,P)";
    let start = app.request(json!({"op":"new","source":source}));
    assert_eq!(start["ok"], true, "{start}");
    assert_eq!(
        app.request(json!({"op":"visibility","name":"P","visible":false}))["ok"],
        true
    );
    let broken = app.request(json!({"op":"move","name":"B","x":0,"y":0}));
    assert_eq!(broken["ok"], true);
    assert!(broken["publicationError"].is_string(), "{broken}");
    let inspected = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&inspected, "L")["value"], Value::Null);
    assert_eq!(row(&inspected, "P")["pointExpression"]["defined"], false);
    for format in ["svg", "pdf", "emf", "tikz"] {
        let denied = app.request(json!({"op":"export","format":format}));
        assert_eq!(denied["ok"], false, "{format}: {denied}");
    }
    assert_eq!(
        app.request(json!({"op":"move","name":"B","x":4,"y":0}))["ok"],
        true
    );
    assert_eq!(
        app.request(json!({"op":"export","format":"pdf"}))["ok"],
        true
    );
    app.finish();
}

#[test]
fn named_function_captures_follow_geometry_and_invalidate_plots() {
    let mut app = Client::start("--session", None);
    let source = "A=(0,0)\nB=(3,4)\ns=segment(A,B)\nL=length(s)\nf=function(x,L*x) # definition\nb=scalar(f(0.5))\nP=point(b,f(b/5))\ncs=coords(A,-2,2,-15,15,1,1)\ng=plot(cs,f(x),-2,2)";
    let first = app.request(json!({"op":"new","source":source}));
    assert_eq!(first["ok"], true, "{first}");
    let fid = row(&first, "f")["id"].clone();
    assert_eq!(row(&first, "f")["kind"], "function");
    assert_eq!(row(&first, "f")["function"]["parameter"], "x");
    assert_eq!(row(&first, "f")["function"]["defined"], true);
    assert_eq!(row(&first, "b")["value"], 2.5);
    assert_eq!(row(&first, "P")["measure"], json!([2.5, 2.5]));
    let original = app.export();
    assert_eq!(
        app.request(json!({"op":"move","name":"B","x":6,"y":8}))["ok"],
        true
    );
    let updated = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&updated, "b")["value"], 5.0);
    assert_eq!(row(&updated, "P")["measure"], json!([5., 10.]));
    let moved = app.export();
    assert_ne!(moved, original);
    let edited = app.request(json!({"op":"setFunction","name":"f","expression":"L+x"}));
    assert_eq!(edited["ok"], true, "{edited}");
    let edited = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&edited, "b")["value"], 10.5);
    assert_eq!(row(&edited, "f")["id"], fid);
    assert!(edited["document"]["source"]
        .as_str()
        .unwrap()
        .contains("# definition"));
    assert_ne!(app.export(), moved);
    assert_eq!(app.request(json!({"op":"undo"}))["ok"], true);
    assert_eq!(app.export(), moved);
    assert_eq!(
        app.request(json!({"op":"rename","name":"f","to":"fnNew"}))["ok"],
        true
    );
    let renamed = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&renamed, "fnNew")["id"], fid);
    let rs = renamed["document"]["source"].as_str().unwrap();
    assert!(rs.contains("fnNew=function(x,L*x)"));
    assert!(rs.contains("b=scalar(fnNew(0.5))"));
    assert!(rs.contains("plot(cs,fnNew(x),-2,2)"));
    assert_eq!(
        app.request(json!({"op":"open","document":renamed["document"]}))["ok"],
        true
    );
    assert_eq!(
        row(&app.request(json!({"op":"inspect"})), "P")["measure"],
        json!([5., 10.])
    );
    let copied = app.request(json!({"op":"copy","names":["g"]}));
    assert_eq!(copied["ok"], true);
    let pasted = app.request(json!({"op":"paste","payload":copied["payload"],"offset":[1,2]}));
    assert_eq!(pasted["ok"], true, "{pasted}");
    assert_eq!(pasted["pasteInPlace"], true);
    app.finish();
}

#[test]
fn named_function_type_scope_cycles_and_domain_are_not_silently_accepted() {
    let mut app = Client::start("--session", None);
    let source="A=(0,0)\ncs=coords(A,-2,2,-3,3,1,1)\nf=function(x,x^2+1)\nb=scalar(f(f(1)))\ng=plot(cs,f(x),-2,2)";
    let good = app.request(json!({"op":"new","source":source}));
    assert_eq!(good["ok"], true, "{good}");
    assert_eq!(row(&good, "b")["value"], 5.0);
    for bad_source in [
        "f=function(x,f(x))",
        "f=function(x,g(x))\ng=function(x,x)",
        "b=scalar(f(1))\nf=function(x,b*x)",
        "f=function(x,x)\nb=scalar(f)",
        "f=scalar(2)\nb=scalar(f(1))",
        "f=function(t,t^2)",
    ] {
        let bad = app.request(json!({"op":"apply","source":bad_source}));
        assert_eq!(bad["ok"], false, "{bad_source}: {bad}");
        assert_eq!(
            app.request(json!({"op":"inspect"}))["document"],
            good["document"]
        );
    }
    let invalid="A=(0,0)\ncs=coords(A,-2,2,-3,3,1,1)\nf=function(x,tan(x))\na=scalar(f(5*pi/2))\ng=plot(cs,a/1e16,-2,2)";
    let r = app.request(json!({"op":"apply","source":invalid}));
    assert_eq!(r["ok"], true, "{r}");
    let state = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&state, "a")["value"], Value::Null);
    assert_eq!(row(&state, "g")["plot"]["defined"], false);
    for format in ["svg", "pdf", "emf", "tikz"] {
        assert_eq!(
            app.request(json!({"op":"export","format":format}))["ok"],
            false
        );
    }
    assert_eq!(
        app.request(json!({"op":"setScalar","name":"a","expression":"f(5*pi/2+1e-10)"}))["ok"],
        true
    );
    assert_eq!(
        app.request(json!({"op":"export","format":"svg"}))["ok"],
        true
    );
    app.finish();
}

#[test]
fn mcp_edits_share_geometry_and_named_function_transactions() {
    let mut app = Client::start("--mcp", None);
    let decode = |v: &Value| {
        serde_json::from_str::<Value>(v["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let state = decode(&app.tool(1, "scene.inspect", json!({})));
    let source="A=(0,0)\nB=(3,4)\ns=segment(A,B)\nL=length(s)\nf=function(x,L*x)\na=scalar(f(2))\nP=point(a,L)";
    let initial=decode(&app.tool(2,"scene.apply",json!({"revision":state["revision"],"preview":false,"edits":[{"op":"apply","source":source}]})));
    assert_eq!(row(&initial, "a")["value"], 10.0);
    let edits = json!([
        {"op":"setFunction","name":"f","expression":"L+x"},
        {"op":"setScalar","name":"a","expression":"f(3)"},
        {"op":"setExpressionPoint","name":"P","expressions":["a","L+1"]}
    ]);
    let preview = decode(&app.tool(
        3,
        "scene.apply",
        json!({"revision":initial["revision"],"preview":true,"edits":edits}),
    ));
    assert_eq!(row(&preview, "P")["measure"], json!([8., 6.]));
    assert_eq!(preview["revision"], initial["revision"]);
    let unedited = decode(&app.tool(4, "scene.inspect", json!({})));
    assert_eq!(row(&unedited, "P")["measure"], json!([10., 5.]));
    let updated = decode(&app.tool(
        5,
        "scene.apply",
        json!({"revision":initial["revision"],"preview":false,"edits":edits}),
    ));
    assert_eq!(row(&updated, "P")["measure"], json!([8., 6.]));
    assert_eq!(
        updated["revision"].as_u64().unwrap(),
        initial["revision"].as_u64().unwrap() + 1
    );
    app.finish();
}
