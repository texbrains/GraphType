use super::*;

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
fn native_pdf_page_centers_clips_and_preserves_scale_and_session() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut app = Client::start("--session", None);
    let opened = app.request(json!({
        "op":"apply",
        "source":"A=(0,0)\nB=(4,2)\ns=segment(A,B)\nC=(2,1)\ncaption=text(C,\"Native PDF 中文\")"
    }));
    assert_eq!(opened["ok"], true);
    let snapshot = app.request(json!({"op":"inspect"}));
    let region = [0, 0, 900, 450];
    let page = json!({"size":[800,600],"margins":[20,40,60,80]});
    let export = |app: &mut Client, width: Option<f64>, paper: Value| {
        let mut cmd = json!({"op":"export","format":"pdf","region":region,"page":paper});
        if let Some(width) = width {
            cmd["width"] = json!(width);
        }
        let reply = app.request(cmd);
        assert_eq!(reply["ok"], true, "{reply}");
        String::from_utf8(STANDARD.decode(reply["base64"].as_str().unwrap()).unwrap()).unwrap()
    };
    let fit = export(&mut app, None, page.clone());
    // Printable area 720 x 480 CSS pixels. The 2:1 crop fits at 720 x 360
    // and centers vertically at y=100 (top margin 40 plus 60).
    assert!(fit.contains("/MediaBox [0 0 600 450]"));
    assert!(fit.contains("1 0 0 1 20 100 cm 0 0 720 360 re W n"));
    assert!(fit.contains("/ToUnicode") && fit.contains("BT"));
    let fixed = export(&mut app, Some(400.), page.clone());
    assert!(fixed.contains("/MediaBox [0 0 600 450]"));
    assert!(fixed.contains("1 0 0 1 180 180 cm 0 0 400 200 re W n"));

    let normal = app.request(json!({"op":"export","format":"pdf","region":region,"width":400}));
    let normal =
        String::from_utf8(STANDARD.decode(normal["base64"].as_str().unwrap()).unwrap()).unwrap();
    assert!(normal.contains("/MediaBox [0 0 300 150]"));
    assert!(!normal.contains(" re W n"));
    for bad in [
        json!({"op":"export","format":"pdf","page":page}),
        json!({"op":"export","format":"emf","page":page,"region":region}),
        json!({"op":"export","format":"pdf","page":page,"region":region,"width":721}),
        json!({"op":"export","format":"pdf","page":page,"region":region,"width":0}),
        json!({"op":"export","format":"pdf","page":{"size":[800,600],"margins":[-1,0,0,0]},"region":region}),
        json!({"op":"export","format":"pdf","page":{"size":[800,600],"margins":[0,300,0,300]},"region":region}),
        json!({"op":"export","format":"pdf","page":{"size":[0,600],"margins":[0,0,0,0]},"region":region}),
        json!({"op":"export","format":"pdf","page":{"size":[800,600],"margins":[0,0,0]},"region":region}),
        json!({"op":"export","format":"pdf","page":page,"region":[1,0,1,1]}),
    ] {
        assert_eq!(app.request(&bad)["ok"], false, "{bad}");
    }
    let after = app.request(json!({"op":"inspect"}));
    assert_eq!(after["document"], snapshot["document"]);
    assert_eq!(after["revision"], snapshot["revision"]);
    let scaled = app.request(json!({"op":"publicationScale","publication":{"mmPerWorldUnit":0.5}}));
    assert_eq!(scaled["ok"], true);
    // Fit explicitly supersedes any saved model scale; the UI sends width
    // itself when the user selects document or fixed physical scale.
    assert_eq!(export(&mut app, None, page), fit);
    app.finish();
}
