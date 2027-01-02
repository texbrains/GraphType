use graphtype::{Edit, Editor, Scene, Shape};
use serde_json::{json, Value};

fn edit(v: Value) -> Edit {
    serde_json::from_value(v).unwrap()
}
fn commit(e: &mut Editor, v: Value) {
    e.edit(vec![edit(v)], false, |_, _| Ok(())).unwrap();
}
fn reject(e: &mut Editor, v: Value) {
    let old = e.current().document().clone();
    let revision = e.revision();
    assert!(
        e.edit(vec![edit(v.clone())], false, |_, _| Ok(())).is_err(),
        "{v}"
    );
    assert_eq!(e.current().document(), &old);
    assert_eq!(e.revision(), revision);
}
fn draw(mode: &str, nodes: Value) -> Value {
    json!({"op":"draw","mode":mode,"points":nodes})
}
fn p(x: f64, y: f64) -> Value {
    json!({"position":[x,y]})
}

#[test]
fn gesture_is_atomic_and_preview_does_not_consume_ids() {
    let mut e = Editor::default();
    let draw = draw("segment", json!([p(0., 0.), p(4., 0.)]));
    let preview = e
        .edit(vec![edit(draw.clone())], true, |s, _| {
            Ok(s.document().clone())
        })
        .unwrap();
    assert!(e.current().document().source.is_empty());
    assert_eq!(e.revision(), 0);
    assert!(e.undo().is_err());
    commit(&mut e, draw);
    assert_eq!(e.current().document(), &preview);
    assert_eq!(e.revision(), 1);
    assert_eq!(
        e.current().shape("s"),
        Some(Shape::Segment([(0., 0.), (4., 0.)]))
    );
    for n in ["N", "N1"] {
        assert!(preview.objects[n].hidden && preview.objects[n].auto_helper);
    }
    assert!(!preview.objects["s"].auto_helper);
    e.undo().unwrap();
    assert!(e.current().document().objects.is_empty());
    e.redo().unwrap();
    assert_eq!(e.current().document(), &preview);
    assert_eq!(Scene::open(preview.clone()).unwrap().document(), &preview);
}

#[test]
fn point_reuse_and_provenance_survive_native_roundtrip_and_copy() {
    let mut e = Editor::default();
    commit(&mut e, draw("point", json!([p(1., 2.)])));
    let a = e.current().document().objects["A"].id;
    commit(&mut e, draw("circle", json!([{"id":a},p(4.,2.)])));
    let before = e.current().document().clone();
    assert_eq!(before.objects.len(), 3);
    assert!(!before.objects["A"].hidden && !before.objects["A"].auto_helper);
    assert!(before.objects["N"].auto_helper);
    assert_eq!(before.objects["A"].id, a);
    assert!(before.source.contains("c = circle(A, N)"));
    let c = e.current().copy(&["c".into()]).unwrap();
    commit(&mut e, json!({"op":"paste","payload":c,"offset":[5.,0.]}));
    assert!(e.current().document().objects["N_2"].auto_helper);
    let n = e.current().copy(&["N".into()]).unwrap();
    commit(&mut e, json!({"op":"paste","payload":n,"offset":[5.,0.]}));
    assert!(!e.current().document().objects["N_3"].auto_helper);
    commit(&mut e, json!({"op":"visibility","name":"N","visible":true}));
    assert!(!e.current().document().objects["N"].auto_helper);
    assert!(Scene::open(e.current().document().clone()).is_ok());
    e.undo().unwrap();
    assert!(e.current().document().objects["N"].auto_helper);
    commit(&mut e, json!({"op":"rename","name":"N","to":"B"}));
    assert!(!e.current().document().objects["B"].auto_helper);
}

#[test]
fn malformed_stale_and_degenerate_gestures_cannot_leave_helpers() {
    let mut e = Editor::default();
    commit(
        &mut e,
        json!({"op":"apply","source":"A=(0,0)\nB=(3,0)\nl=line(A,B)"}),
    );
    let doc = e.current().document().clone();
    let a = doc.objects["A"].id;
    let line = doc.objects["l"].id;
    for bad in [
        draw("segment", json!([p(0., 0.), p(0., 0.)])),
        draw("circle", json!([{"id":a},{"id":a}])),
        draw("line", json!([p(1.,0.),{"id":999999}])),
        draw("segment", json!([p(1.,0.),{"id":line}])),
        draw("segment", json!([p(1., 0.), p(1e20, 0.)])),
        draw("segment", json!([{"id":a,"position":[1.,2.]},p(2.,1.)])),
        draw("point", json!([{"id":a}])),
        draw("polygon", json!([p(1., 2.), p(3., 4.)])),
        json!({"op":"draw","mode":"path","points":[p(0.,0.),p(1.,1.)],"arities":[3]}),
        json!({"op":"draw","mode":"path","points":[p(0.,0.),{"draftIndex":2}],"arities":[1]}),
    ] {
        reject(&mut e, bad);
    }
    commit(&mut e, draw("arrow", json!([{"id":a},p(1.,2.)])));
    assert_eq!(e.current().document().objects["N"].id, 4);
    let mut bad = e.current().document().clone();
    bad.objects.get_mut("l").unwrap().auto_helper = true;
    assert!(Scene::open(bad).is_err());
}

#[test]
fn mixed_closed_path_references_earlier_draft_node_without_duplicate() {
    let mut e = Editor::default();
    commit(
        &mut e,
        json!({"op":"draw","mode":"closedpath",
        "points":[p(0.,0.),p(2.,0.),p(2.,2.),{"draftIndex":0}],
        "arities":[1,2]}),
    );
    let d = e.current().document();
    assert_eq!(d.objects.len(), 4);
    assert!(d.source.contains("path(N, line(N1), quad(N2, N), close)"));
    assert!(e.current().path_geometry("path").is_some());
    assert!(Scene::open(d.clone()).is_ok());
}
