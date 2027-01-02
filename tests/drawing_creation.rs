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

#[test]
fn du1b_reorders_roles_and_constructs_from_real_triangle_sides() {
    let mut e = Editor::default();
    commit(
        &mut e,
        draw("triangle", json!([p(0., 0.), p(4., 0.), p(0., 3.)])),
    );
    let d = e.current().document().clone();
    let tri = d.objects["tri"].id;
    let a = d.objects["N"].id;
    let b = d.objects["N1"].id;
    let c = d.objects["N2"].id;
    let side = |i| json!({"id":tri,"side":i});
    commit(&mut e, draw("midpoint", json!([side(0)])));
    assert_eq!(e.current().shape("M"), Some(Shape::Point((2., 0.))));
    assert_eq!(
        e.current().document().objects.len(),
        5,
        "midpoint should not leave an unused edge"
    );
    commit(&mut e, draw("foot", json!([side(0),{"id":c}])));
    assert_eq!(e.current().shape("H"), Some(Shape::Point((0., 0.))));
    assert!(e.current().document().objects["s"].hidden);
    assert!(e.current().document().source.contains("s = segment(N, N1)"));
    let line = e.current().document().objects["s"].id;
    commit(&mut e, draw("parallel", json!([{"id":line},p(5.,2.)])));
    assert!(matches!(e.current().shape("p"), Some(Shape::Line(_))));
    commit(&mut e, draw("rightangle", json!([side(2), side(0)])));
    assert!(matches!(
        e.current().shape("r"),
        Some(Shape::Angle(_, true))
    ));
    reject(&mut e, draw("rightangle", json!([side(0), side(1)])));
    commit(&mut e, draw("incircle", json!([{"id":tri}])));
    let Some(Shape::Circle(inner)) = e.current().shape("ci") else {
        panic!()
    };
    assert!((inner.radius - 1.).abs() < 1e-12);
    commit(
        &mut e,
        draw("circumcircle", json!([{"id":a},{"id":b},{"id":c}])),
    );
    let Some(Shape::Circle(outer)) = e.current().shape("co") else {
        panic!()
    };
    assert!((outer.radius - 2.5).abs() < 1e-12);
    commit(&mut e, draw("measure", json!([{"id":tri}])));
    commit(&mut e, draw("distance", json!([{"id":a},{"id":b}])));
    assert!(e.current().document().source.contains("measure(tri)"));
    commit(
        &mut e,
        json!({"op":"draw","mode":"formula","points":[side(1)],"content":"a+b"}),
    );
    assert!(e.current().document().objects["s2"].hidden);
    assert!(e.current().document().source.contains("note = formula(s2,"));
    let old = e.current().document().clone();
    commit(&mut e, json!({"op":"move","name":"N1","x":8,"y":0}));
    assert_eq!(e.current().shape("M"), Some(Shape::Point((4., 0.))));
    e.undo().unwrap();
    assert_eq!(e.current().document(), &old);
    assert!(Scene::open(old).is_ok());
}

#[test]
fn du1b_degenerate_and_ambiguous_roles_reject_whole_gesture() {
    let mut e = Editor::default();
    reject(
        &mut e,
        draw("triangle", json!([p(0., 0.), p(1., 1.), p(2., 2.)])),
    );
    commit(
        &mut e,
        json!({"op":"apply","source":"A=(0,0)\nB=(4,0)\nC=(1,1)\ns=segment(A,B)\nc=circle(A,B)"}),
    );
    let d = e.current().document().clone();
    let id = |n: &str| json!({"id":d.objects[n].id});
    reject(&mut e, draw("tangent", json!([id("c"), id("C")])));
    reject(&mut e, draw("foot", json!([id("c"), p(1., 2.)])));
    reject(
        &mut e,
        draw("midpoint", json!([{"id":d.objects["s"].id,"side":0}])),
    );
    reject(
        &mut e,
        json!({"op":"draw","mode":"intersect","points":[id("s"),id("c")],"branch":3}),
    );
    reject(&mut e, draw("measure", json!([id("s"), id("C")])));
    reject(
        &mut e,
        json!({"op":"draw","mode":"formula","points":[p(0.,0.)],"content":""}),
    );
    commit(
        &mut e,
        json!({"op":"draw","mode":"text","points":[p(1.,2.)],"content":"中文 \"text\"\n$ x^2 $"}),
    );
    assert!(e.current().document().objects["N"].auto_helper);
    assert!(e.current().document().objects["N"].hidden);
    assert!(Scene::open(e.current().document().clone()).is_ok());
    e.undo().unwrap();
    assert_eq!(e.current().document(), &d);
}

#[test]
fn du2_scoped_reclaim_protects_shared_user_locked_and_preserved_points() {
    let mut e = Editor::default();
    commit(&mut e, draw("point", json!([p(0., 0.)])));
    let a = e.current().document().objects["A"].id;
    commit(&mut e, draw("segment", json!([{"id":a},p(4.,0.)])));
    let n = e.current().document().objects["N"].id;
    commit(&mut e, draw("circle", json!([{"id":n},p(6.,0.)])));
    assert!(e
        .current()
        .deletion_helpers(&["s".into()])
        .unwrap()
        .is_empty());
    commit(&mut e, json!({"op":"delete","name":"s"}));
    assert!(e.current().document().objects.contains_key("N"));
    assert!(e.current().document().objects.contains_key("A"));
    commit(&mut e, json!({"op":"lock","name":"N1","locked":true}));
    let before = e.current().document().clone();
    assert_eq!(e.current().deletion_helpers(&["c".into()]).unwrap(), ["N"]);
    commit(&mut e, json!({"op":"delete","name":"c"}));
    assert!(!e.current().document().objects.contains_key("N"));
    assert!(e.current().document().objects["N1"].locked);
    assert_eq!(e.current().document().objects.len(), 2);
    e.undo().unwrap();
    assert_eq!(e.current().document(), &before);
    commit(&mut e, json!({"op":"keepHelper","name":"N"}));
    assert!(
        e.current().document().objects["N"].hidden
            && !e.current().document().objects["N"].auto_helper
    );
    commit(&mut e, json!({"op":"delete","name":"c"}));
    assert!(e.current().document().objects.contains_key("N"));
    assert!(Scene::open(e.current().document().clone()).is_ok());
}

#[test]
fn du2_cleanup_preview_preserves_unrelated_orphans_and_validates_live_references() {
    let mut e = Editor::default();
    commit(&mut e, draw("segment", json!([p(0., 0.), p(4., 0.)])));
    // An explicit source edit can leave orphan helpers; do not silently delete them.
    commit(
        &mut e,
        json!({"op":"apply","source":"N = (0, 0)\nN1 = (4, 0)\nA = (9,9)"}),
    );
    assert_eq!(e.current().orphan_helpers(), ["N", "N1"]);
    commit(&mut e, draw("segment", json!([p(1., 1.), p(2., 2.)])));
    commit(&mut e, json!({"op":"delete","name":"s"}));
    assert_eq!(e.current().orphan_helpers(), ["N", "N1"]);
    commit(&mut e, json!({"op":"append","source":"a=xcoord(N)"}));
    assert_eq!(e.current().orphan_helpers(), ["N1"]);
    reject(&mut e, json!({"op":"cleanupHelpers","names":["N","N1"]}));
    reject(&mut e, json!({"op":"cleanupHelpers","names":["A"]}));
    let before = e.current().document().clone();
    commit(&mut e, json!({"op":"cleanupHelpers","names":["N1"]}));
    assert!(e.current().document().objects.contains_key("N"));
    assert!(e.current().document().objects.contains_key("A"));
    e.undo().unwrap();
    assert_eq!(e.current().document(), &before);
    for _ in 0..100 {
        commit(&mut e, draw("segment", json!([p(1., 1.), p(2., 2.)])));
        commit(&mut e, json!({"op":"delete","name":"s"}));
    }
    assert_eq!(e.current().document().objects, before.objects);
    assert_eq!(
        e.current().document().source.trim_end(),
        before.source.trim_end()
    );
}

#[test]
fn du2_selected_curve_and_region_operations_are_dynamic_and_atomic() {
    let mut e = Editor::default();
    commit(
        &mut e,
        json!({"op":"apply","source":"A=(0,0)\nB=(4,0)\nC=(0,3)\ns=segment(A,B)\nc=circle(A,B)\nd=circle(B,A)\nt=triangle(A,B,C)\nci=incircle(A,B,C)"}),
    );
    let doc = e.current().document().clone();
    let id = |n: &str| doc.objects[n].id;
    commit(
        &mut e,
        json!({"op":"construct","mode":"pointon","ids":[id("s")],"parameters":[0.5]}),
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((2., 0.))));
    commit(
        &mut e,
        json!({"op":"construct","mode":"tangentat","ids":[id("c")],"parameters":[0.0]}),
    );
    commit(
        &mut e,
        json!({"op":"construct","mode":"trim","ids":[id("s")],"parameters":[0.2,0.8]}),
    );
    reject(
        &mut e,
        json!({"op":"construct","mode":"trim","ids":[id("s")],"parameters":[0.8,0.2]}),
    );
    reject(
        &mut e,
        json!({"op":"construct","mode":"pointon","ids":[id("s")],"parameters":[9.0]}),
    );
    reject(
        &mut e,
        json!({"op":"construct","mode":"union","ids":[id("s"),id("c")]}),
    );
    for mode in ["union", "intersection", "difference", "xor"] {
        commit(
            &mut e,
            json!({"op":"construct","mode":mode,"ids":[id("c"),id("d")]}),
        );
    }
    commit(
        &mut e,
        json!({"op":"construct","mode":"center","ids":[id("ci")]}),
    );
    let Some(Shape::Point(center)) = e.current().shape("O") else {
        panic!()
    };
    assert!((center.0 - 1.).abs() < 1e-12 && (center.1 - 1.).abs() < 1e-12);
    assert!(e.current().document().source.contains("O = center(ci)"));
    assert_eq!(e.current().dependents("ci").unwrap(), ["O"]);
    reject(&mut e, json!({"op":"append","source":"bad=center(s)"}));
    commit(&mut e, json!({"op":"move","name":"B","x":8,"y":0}));
    assert_eq!(e.current().shape("P"), Some(Shape::Point((4., 0.))));
    let Some(Shape::Circle(circle)) = e.current().shape("ci") else {
        panic!()
    };
    assert_eq!(e.current().shape("O"), Some(Shape::Point(circle.center)));
    assert!(Scene::open(e.current().document().clone()).is_ok());
}
