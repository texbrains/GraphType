use super::*;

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
