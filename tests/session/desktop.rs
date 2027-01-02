use super::*;

#[test]
fn examples_start_clean_and_label_edits_use_the_same_transaction_as_geometry() {
    let mut app = Client::start("--session", None);
    for source in [
        include_str!("../../examples/triangle.txt"),
        include_str!("../../examples/circles.txt"),
        include_str!("../../examples/midline.txt"),
        include_str!("../../examples/similar.txt"),
        include_str!("../../examples/inscribed.txt"),
        include_str!("../../examples/orthocenter.txt"),
        include_str!("../../examples/tangents.txt"),
        include_str!("../../examples/incline.txt"),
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
            "diagnosticDetails",
            "undefinedObjects",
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
    let source = include_str!("../../examples/measurements.txt");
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
fn session_switches_language_without_editing_or_resetting_history() {
    let mut app = Client::start("--session", None);
    let source = json!({"op":"apply","source":"A=(0,0)\ns=segment(A,A)"});
    let before = app.request(&source);
    assert_eq!(before["warnings"], json!(["s: The two points coincide."]));
    let expected = json!([{"objectId":before["document"]["objects"]["s"]["id"],
                          "line":2,"code":"coincident"}]);
    assert_eq!(before["geometryDiagnostics"], expected);
    let details = &before["diagnosticDetails"][0];
    assert_eq!(details["objectId"], expected[0]["objectId"]);
    assert_eq!(details["code"], "coincident");
    assert_eq!(details["line"], 2);
    assert_eq!(details["state"], "undefined");
    assert_eq!(details["message"], before["warnings"][0]);
    assert_eq!(before["undefinedObjects"], json!([expected[0]["objectId"]]));
    let switched = app.request(json!({"op":"language","language":"zh_CN"}));
    assert_eq!(switched["ok"], true);
    assert_eq!(switched["geometryDiagnostics"], expected);
    assert_eq!(
        switched["diagnosticDetails"][0]["message"],
        switched["warnings"][0]
    );
    assert_eq!(switched["warnings"], json!(["s：两点重合"]));
    for field in ["revision", "canUndo", "canRedo"] {
        assert_eq!(before[field], switched[field]);
    }
    assert!(switched.get("serial").is_none());
    assert!(switched.get("document").is_none());
    let invalid = app.request(json!({"op":"apply","source":"A=(1,2)\ns=segment(A,B)"}));
    assert_eq!(invalid["error"], "第 2 行：未定义“B”");
    assert_eq!(invalid["errorLine"], 2);
    let rejected = app.request(json!({"op":"language","language":"unsupported"}));
    assert_eq!(rejected["ok"], false);
    let undo = app.request(json!({"op":"undo"}));
    assert_eq!(undo["ok"], true);
    let redo = app.request(json!({"op":"redo"}));
    assert_eq!(redo["warnings"], switched["warnings"]);
    assert_eq!(redo["geometryDiagnostics"], expected);
    assert_eq!(undo["geometryDiagnostics"], json!([]));
    assert_eq!(undo["diagnosticDetails"], json!([]));
    assert_eq!(undo["undefinedObjects"], json!([]));
    let english = app.request(json!({"op":"language","language":"en"}));
    assert_eq!(english["warnings"], before["warnings"]);
    assert_eq!(english["revision"], redo["revision"]);
    let restored = app.request(json!({"op":"inspect"}));
    assert_eq!(restored["document"], before["document"]);
    app.finish();
}

#[test]
fn language_revalidates_only_the_rejected_draft_without_committing() {
    let mut app = Client::start("--session", Some("en"));
    let opened = app.request(json!({"op":"new","source":"A=(0,0)"}));
    let accepted = app.request(json!({"op":"apply","source":"A=(1,0)"}));
    let old_svg = app.export();
    let rejected = "A=(1,0)\nB=midpoint(A,Missing)";
    let initial_error = app.request(json!({"op":"apply","source":rejected}));
    assert_eq!(initial_error["ok"], false);
    let zh = app.request(json!({"op":"language","language":"zh_CN","draft":rejected}));
    assert_eq!(zh["ok"], true);
    assert_eq!(zh["revision"], accepted["revision"]);
    assert_eq!(zh["canUndo"], true);
    assert_eq!(zh["canRedo"], false);
    assert_eq!(zh["draftDiagnostic"]["line"], 2);
    assert_ne!(zh["draftDiagnostic"]["message"], initial_error["error"]);
    assert!(zh.get("serial").is_none());
    let en = app.request(json!({"op":"language","language":"en","draft":rejected}));
    assert_eq!(en["draftDiagnostic"]["message"], initial_error["error"]);
    let valid = app.request(json!({"op":"language","language":"en","draft":"A=(2,0)"}));
    assert_eq!(valid["draftDiagnostic"], Value::Null);
    assert_eq!(app.export(), old_svg);
    let undo = app.request(json!({"op":"undo"}));
    assert_eq!(undo["revision"], accepted["revision"].as_u64().unwrap() + 1);
    let snapshot = app.request(json!({"op":"inspect"}));
    assert_eq!(snapshot["document"], opened["document"]);
    app.finish();
}
