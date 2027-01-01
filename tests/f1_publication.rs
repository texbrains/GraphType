//! Through the same JSON-lines session used by the desktop: typed numeric
//! metadata, incremental geometry, publication guards and unchanged output.
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
};

struct Client {
    child: Child,
    out: BufReader<ChildStdout>,
}
impl Client {
    fn start() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_graphtype"))
            .arg("--session")
            .env("GRAPHTYPE_LANGUAGE", "en")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Self { child, out }
    }
    fn request(&mut self, request: Value) -> Value {
        writeln!(self.child.stdin.as_mut().unwrap(), "{request}").unwrap();
        let mut line = String::new();
        assert!(self.out.read_line(&mut line).unwrap() > 0);
        serde_json::from_str(&line).unwrap()
    }
    fn ok(&mut self, request: Value) -> Value {
        let r = self.request(request);
        assert_eq!(r["ok"], true, "{r}");
        r
    }
    fn finish(mut self) {
        drop(self.child.stdin.take());
        assert!(self.child.wait().unwrap().success());
    }
}
fn row<'a>(frame: &'a Value, name: &str) -> &'a Value {
    frame["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap()
}
fn id(frame: &Value, name: &str) -> String {
    row(frame, name)["id"].as_u64().unwrap().to_string()
}
fn close(value: &Value, expected: f64) {
    assert!(
        (value.as_f64().unwrap() - expected).abs() < 1e-10,
        "{value} != {expected}"
    );
}
const FORMATS: [&str; 6] = ["svg", "svg-text", "svg-embedded", "pdf", "emf", "tikz"];

#[test]
fn getters_and_expression_point_rows_update_without_replacing_the_whole_schema() {
    let mut app = Client::start();
    let source="A=(0,0)\nB=(4,0)\nC=(0,3)\ns=segment(A,B)\nc=circle(A,B)\nT=triangle(A,B,C)\na=angle(B,A,C)\nL=length(s)\nR=radius(c)\nS=area(T)\nK=anglevalue(a)\nX=xcoord(B)\nY=ycoord(C)\nP=point(L/2,Y/3)";
    let first = app.ok(json!({"op":"new","source":source}));
    for (name, accessor, target, unit, expected) in [
        ("L", "length", "s", "world", 4.),
        ("R", "radius", "c", "world", 4.),
        ("S", "area", "T", "world2", 6.),
        ("K", "anglevalue", "a", "rad", std::f64::consts::FRAC_PI_2),
        ("X", "xcoord", "B", "world", 4.),
        ("Y", "ycoord", "C", "world", 3.),
    ] {
        let r = row(&first, name);
        assert_eq!(r["kind"], "geometryvalue");
        close(&r["value"], expected);
        assert_eq!(
            r["geometryValue"],
            json!({"accessor":accessor,"target":row(&first,target)["id"],"unit":unit})
        );
        assert!(row(&first, target)["numericQueries"]
            .as_array()
            .unwrap()
            .contains(&json!(accessor)));
        assert!(r.get("numericQueries").is_none());
    }
    let p = row(&first, "P");
    assert_eq!(p["kind"], "expressionpoint");
    assert_eq!(p["measure"], json!([2., 1.]));
    assert_eq!(
        p["pointExpression"],
        json!({"expressions":["L/2","Y/3"],"defined":true})
    );
    assert_eq!(p["numericQueries"], json!(["xcoord", "ycoord"]));
    let point = first["upsert"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == p["id"] && n["layer"] == 2)
        .unwrap();
    assert_eq!(point["point"]["free"], false);
    let preview = app.ok(json!({"op":"move","name":"B","x":2,"y":0,"preview":true}));
    assert!(preview.get("numericUpdates").is_none() && preview.get("measurements").is_none());
    let moved = app.ok(json!({"op":"move","name":"B","x":2,"y":0}));
    assert!(
        moved.get("objects").is_none(),
        "drag must not resend full schema"
    );
    for (name, value) in [("L", 2.), ("R", 2.), ("S", 3.), ("X", 2.)] {
        close(&moved["numericUpdates"][id(&first, name)]["value"], value);
    }
    assert!(moved["numericUpdates"].get(id(&first, "Y")).is_none());
    assert_eq!(moved["measurements"][id(&first, "P")], json!([1., 1.]));
    let edited=app.ok(json!({"op":"apply","source":source.replace("B=(4,0)","B=(2,0)").replace("X=xcoord(B)","X=ycoord(B)")}));
    assert!(edited.get("objects").is_none());
    assert_eq!(
        edited["numericUpdates"][id(&first, "X")]["geometryValue"]["accessor"],
        "ycoord"
    );
    close(&edited["numericUpdates"][id(&first, "X")]["value"], 0.);
    for fmt in FORMATS {
        app.ok(json!({"op":"export","format":fmt,"region":"auto"}));
    }
    app.finish();
}

#[test]
fn hidden_undefined_expression_point_blocks_visible_descendants_but_not_hidden_branch() {
    let mut app = Client::start();
    let source="A=(0,0)\nB=(4,0)\nC=(0,3)\ns=segment(A,B)\nL=length(s)\nP=point(sqrt(L-3),1)\nQ=midpoint(P,C)\nr=segment(Q,B)";
    let good = app.ok(json!({"op":"new","source":source}));
    app.ok(json!({"op":"batch","edits":[{"op":"visibility","name":"P","visible":false},{"op":"visibility","name":"Q","visible":false}]}));
    let broken = app.ok(json!({"op":"move","name":"B","x":2,"y":0}));
    let p = id(&good, "P");
    assert_eq!(
        broken["numericUpdates"][&p]["pointExpression"]["defined"],
        false
    );
    assert!(broken["measurements"].get(&p).is_some_and(Value::is_null));
    assert!(broken["publicationError"].is_string());
    let issues = broken["geometryDiagnostics"].as_array().unwrap();
    assert!(issues.iter().any(
        |d| d["objectId"] == row(&good, "r")["id"] && d["code"] == "derived_geometry_undefined"
    ));
    assert!(!issues.iter().any(
        |d| d["objectId"] == row(&good, "Q")["id"] && d["code"] == "derived_geometry_undefined"
    ));
    for fmt in FORMATS {
        assert_eq!(
            app.request(json!({"op":"export","format":fmt}))["ok"],
            false,
            "{fmt}"
        );
    }
    let hidden = app.ok(json!({"op":"visibility","name":"r","visible":false}));
    assert!(hidden["publicationError"].is_null());
    for fmt in FORMATS {
        app.ok(json!({"op":"export","format":fmt,"region":"auto"}));
    }
    app.ok(json!({"op":"visibility","name":"r","visible":true}));
    let recovered = app.ok(json!({"op":"move","name":"B","x":4,"y":0}));
    assert!(recovered["publicationError"].is_null());
    assert_eq!(
        recovered["numericUpdates"][&p]["pointExpression"]["defined"],
        true
    );
    app.finish();
}

#[test]
fn adding_geometry_getters_without_visible_dependents_preserves_every_export_byte() {
    let mut app = Client::start();
    let source =
        "A=(0,0)\nB=(4,0)\ns=segment(A,B)\ncs=coords(A,-2,2,-2,2,1,1)\nf=plot(cs,sin(x),-2,2)";
    app.ok(json!({"op":"new","source":source}));
    let export = |app: &mut Client| {
        FORMATS.map(|format| app.ok(json!({"op":"export","format":format,"region":"paper"})))
    };
    let before = export(&mut app);
    app.ok(json!({"op":"apply","source":format!("{source}\nL=length(s)\nX=xcoord(B)")}));
    assert_eq!(before, export(&mut app));
    app.finish();
}
