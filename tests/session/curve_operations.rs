use super::*;
fn row<'a>(r: &'a Value, name: &str) -> &'a Value {
    r["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == name)
        .unwrap()
}
#[test]
fn curve_operations_transaction_identity_and_publication() {
    let mut app = Client::start("--session", None);
    let source="O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\na=slider(1,0,2,0.1)\nf=plot(cs,x^2,-2,2)\nA=(-2,1)\nB=(2,1)\nl=segment(A,B)\nI=curveintersect(f,l,0.8,0.7) # branch\nP=pointon(f,a)\nL=locus(P,a,0,2)";
    let frame = app.request(json!({"op":"new","source":source}));
    assert_eq!(frame["ok"], true, "{frame}");
    let i = row(&frame, "I");
    let id = i["id"].clone();
    assert!(i["curveOperationInfo"]["residual"].as_f64().unwrap() < 1e-9);
    assert_eq!(
        row(&frame, "L")["curveOperationInfo"]["sampledLocus"],
        false
    );
    for format in ["svg", "svg-text", "svg-embedded", "pdf", "emf", "tikz"] {
        assert_eq!(
            app.request(json!({"op":"export","format":format}))["ok"],
            true,
            "{format}"
        );
    }
    assert_eq!(
        app.request(
            json!({"op":"setCurveOperation","name":"I","definition":"curveintersect(f,l,-0.8,0.3)"})
        )["ok"],
        true
    );
    let inspect = app.request(json!({"op":"inspect"}));
    assert_eq!(row(&inspect, "I")["id"], id);
    assert!(inspect["document"]["source"]
        .as_str()
        .unwrap()
        .contains("I=curveintersect(f,l,-0.8,0.3) # branch"));
    assert!(
        row(&inspect, "I")["curveOperationInfo"]["rootParameters"][0]
            .as_f64()
            .unwrap()
            < 0.
    );
    let prior = inspect["document"].clone();
    assert_eq!(
        app.request(json!({"op":"setCurveOperation","name":"I","definition":"trim(f,0,1)"}))["ok"],
        false
    );
    assert_eq!(app.request(json!({"op":"inspect"}))["document"], prior);
    assert_eq!(
        app.request(json!({"op":"rename","name":"f","to":"curve"}))["ok"],
        true
    );
    let inspect = app.request(json!({"op":"inspect"}));
    assert!(inspect["document"]["source"]
        .as_str()
        .unwrap()
        .contains("curveintersect(curve,l"));
    assert_eq!(
        app.request(json!({"op":"open","document":inspect["document"]}))["ok"],
        true
    );
}
#[test]
fn undefined_curve_operations_gate_publication_and_recover() {
    let mut app = Client::start("--session", None);
    let r=app.request(json!({"op":"new","source":"O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\na=slider(0,0,2,0.1)\nf=plot(cs,1/x,-2,2)\nP=pointon(f,a)\nQ=midpoint(P,O)"}));
    assert_eq!(r["ok"], true);
    assert!(!r["publicationError"].is_null());
    assert_eq!(
        app.request(json!({"op":"export","format":"pdf"}))["ok"],
        false
    );
    assert_eq!(
        app.request(json!({"op":"setSlider","name":"a","value":1}))["ok"],
        true
    );
    assert_eq!(
        app.request(json!({"op":"export","format":"pdf"}))["ok"],
        true
    );
}

#[test]
fn uncertain_crossings_and_poles_never_reach_publication() {
    let mut app = Client::start("--session", None);
    for source in [
        "O=(0,0)\ncs=coords(O,-5,5,-5,5,1,1)\nf=plot(cs,x^2+1,-2,2)\nA=(-2,1)\nB=(2,1)\nl=segment(A,B)\nI=curveintersect(f,l,1,0.7)\nU=uparam(I)\nW=scalar(1/U)\nP=point(W,0)",
        "a=slider(0,0,1,0.01)\nP=point(a,0.01/(a-0.3))\nL=locus(P,a,0,1)",
    ] {
        let r=app.request(json!({"op":"new","source":source}));
        assert_eq!(r["ok"],true);
        assert!(!r["publicationError"].is_null());
        for format in ["svg","svg-text","svg-embedded","pdf","emf","tikz"] {
            assert_eq!(app.request(json!({"op":"export","format":format}))["ok"],false,"{format}");
        }
        let mut doc=r["document"].clone();
        doc["frame"]=json!({"center":[50,-40],"scale":12});
        let reopened=app.request(json!({"op":"open","document":doc}));
        assert_eq!(reopened["ok"],true);
        assert!(!reopened["publicationError"].is_null());
        assert_eq!(app.request(json!({"op":"export","format":"pdf"}))["ok"],false);
    }
    app.finish();
}
