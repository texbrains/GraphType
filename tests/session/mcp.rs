use super::*;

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
fn mcp_construction_style_batches_are_atomic_and_reset_keeps_the_geometry() {
    let mut app = Client::start("--mcp", None);
    let created = app.tool(
        1,
        "scene.apply",
        json!({"revision":0,"preview":false,"edits":[
            {"op":"apply","source":include_str!("../../examples/tangents.txt")},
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
