use graphtype::{Edit, Editor, Scene, Shape};
use kurbo::{PathEl, Shape as _};
use serde_json::{json, Value};

fn edit(v: Value) -> Edit {
    serde_json::from_value(v).unwrap()
}
fn commit(e: &mut Editor, v: Value) {
    e.edit(vec![edit(v)], false, |_, _| Ok(())).unwrap();
}
fn reject(e: &mut Editor, v: Value) {
    let before = e.current().document().clone();
    let rev = e.revision();
    assert!(
        e.edit(vec![edit(v.clone())], false, |_, _| Ok(())).is_err(),
        "unexpected accepted edit: {v}"
    );
    assert_eq!(e.current().document(), &before);
    assert_eq!(e.revision(), rev);
}

#[test]
fn analytic_paths_keep_control_points_bounds_and_exact_verbs() {
    let mut e = Editor::default();
    let source="A=(0,0)\nB=(0,4)\nC=(4,4)\nD=(4,0)\nE=(5,0)\nq = bezier(A,B,C,D) # retained\np=path(A,line(E),quad(C,D),cubic(B,C,A),close)";
    commit(&mut e, json!({"op":"apply","source":source}));
    let path = e.current().path_geometry("q").unwrap();
    assert_eq!(
        path.elements(),
        &[
            PathEl::MoveTo((0., 0.).into()),
            PathEl::CurveTo((0., 4.).into(), (4., 4.).into(), (4., 0.).into())
        ]
    );
    let b = path.bounding_box();
    assert!((b.y1 - 3.).abs() < 1e-12 && b.x0 == 0. && b.x1 == 4.);
    let id = e.current().document().objects["q"].id;
    let p = e.current().path_geometry("p").unwrap();
    assert_eq!(p.elements().len(), 5);
    assert_eq!(p.elements().last(), Some(&PathEl::ClosePath));
    commit(&mut e, json!({"op":"move","name":"B","x":1,"y":5}));
    assert_ne!(e.current().path_geometry("q").unwrap(), path);
    commit(
        &mut e,
        json!({"op":"setPath","name":"q","definition":"path(A,quad(B,D))"}),
    );
    assert_eq!(e.current().document().objects["q"].id, id);
    assert!(e
        .current()
        .document()
        .source
        .contains("q = path(A,quad(B,D)) # retained"));
    assert!(matches!(
        e.current().path_geometry("q").unwrap().elements()[1],
        PathEl::QuadTo(..)
    ));
    reject(
        &mut e,
        json!({"op":"setPath","name":"q","definition":"path(A,line(Missing))"}),
    );
    reject(
        &mut e,
        json!({"op":"setPath","name":"q","definition":"path(A,line(A))\nOther=(2,3)"}),
    );
    reject(
        &mut e,
        json!({"op":"setPath","name":"q","definition":"segment(A,B)"}),
    );
    commit(&mut e, json!({"op":"rename","name":"B","to":"Control"}));
    assert!(e
        .current()
        .document()
        .source
        .contains("q = path(A,quad(Control,D)) # retained"));
    assert!(e.current().document().source.contains("cubic(Control,C,A)"));
    commit(&mut e, json!({"op":"lock","name":"q","locked":true}));
    reject(
        &mut e,
        json!({"op":"setPath","name":"q","definition":"path(A,line(D))"}),
    );
    let reopened = Scene::open(e.current().document().clone()).unwrap();
    assert_eq!(reopened.path_geometry("q"), e.current().path_geometry("q"));
}

#[test]
fn path_style_degeneracy_and_bounds_are_explicit() {
    let mut e = Editor::default();
    commit(
        &mut e,
        json!({"op":"apply","source":"A=(0,0)\nB=(1,0)\nC=(0,1)\np=polygon(A,B,C)\nq=polyline(A,B,C)"}),
    );
    reject(&mut e, json!({"op":"style","name":"q","fill":"#123456"}));
    commit(
        &mut e,
        json!({"op":"style","name":"p","fill":"#123456","fillOpacity":0.4}),
    );
    reject(
        &mut e,
        json!({"op":"setPath","name":"p","definition":"polyline(A,B,C)"}),
    );
    commit(&mut e, json!({"op":"resetstyle","name":"p"}));
    commit(
        &mut e,
        json!({"op":"setPath","name":"p","definition":"polyline(A,B,C)"}),
    );
    assert_eq!(e.current().shape("p"), Some(Shape::Path));
    for name in ["B", "C"] {
        commit(&mut e, json!({"op":"move","name":name,"x":0,"y":0}));
    }
    assert_eq!(e.current().shape("p"), None);
    assert!(e
        .current()
        .geometry_diagnostics()
        .iter()
        .any(|(_, _, code)| *code == "path_degenerate"));
    e.undo().unwrap();
    assert_eq!(e.current().shape("p"), Some(Shape::Path));
    for def in [
        "path(A)",
        "path(A,close)",
        "path(A,close,line(B))",
        "path(A,quad(B))",
        "path(A,cubic(A,B))",
        "polygon(A,B)",
        "bezier(A,B)",
        "path(A,line(q))",
    ] {
        reject(&mut e, json!({"op":"setPath","name":"p","definition":def}));
    }
    let oversized = format!(
        "path(A,{})",
        vec!["line(C)"; graphtype::MAX_PATH_SEGMENTS + 1].join(",")
    );
    reject(
        &mut e,
        json!({"op":"setPath","name":"p","definition":oversized}),
    );
}
