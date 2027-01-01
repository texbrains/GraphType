use graphtype::{Edit, Editor, Scene, Shape};
use serde_json::json;

fn apply(source: &str) -> Edit {
    Edit::Apply {
        source: source.into(),
    }
}

fn edit(value: serde_json::Value) -> Edit {
    serde_json::from_value(value).unwrap()
}

fn commit(e: &mut Editor, edits: Vec<Edit>) {
    e.edit(edits, false, |_, _| Ok(())).unwrap();
}

fn reject(e: &mut Editor, edits: Vec<Edit>) {
    let original = e.current().document().clone();
    let revision = e.revision();
    assert!(e.edit(edits, false, |_, _| Ok(())).is_err());
    assert_eq!(e.current().document(), &original);
    assert_eq!(e.revision(), revision);
}

const SOURCE: &str = "# forward geometry and numeric refs\r\n\
    P = point( a + r , b / 2 ) # computed\r\n\
    a = scalar( l + ax ) # editable\r\n\
    b = area(tr)\r\n\
    r = radius(c)\r\n\
    angle_rad = anglevalue(ang)\r\n\
    ax = xcoord(A)\r\n\
    ay = ycoord(C)\r\n\
    l = length(s)\r\n\
    s = segment(A,B)\r\n\
    c = circle(A,B)\r\n\
    tr = triangle(A,B,C)\r\n\
    ang = angle(B,A,C)\r\n\
    A = (1,2)\r\n\
    B = (4,2)\r\n\
    C = (1,6)\r\n\
    D = midpoint(P,C)\r\n\
    m = measure(s)\r\n";

#[test]
fn raw_getters_update_geometry_in_both_directions_and_ignore_style() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply(SOURCE)]);
    let original = e.current().document().clone();
    for (name, value) in [
        ("l", 3.),
        ("r", 3.),
        ("b", 6.),
        ("ax", 1.),
        ("ay", 6.),
        ("angle_rad", std::f64::consts::FRAC_PI_2),
    ] {
        assert_eq!(e.current().shape(name), Some(Shape::Scalar(value)));
    }
    assert_eq!(e.current().shape("P"), Some(Shape::Point((7., 3.))));
    commit(
        &mut e,
        vec![edit(
            json!({"op":"style","name":"m","precision":0,"unit":"cm"}),
        )],
    );
    assert_eq!(e.current().shape("l"), Some(Shape::Scalar(3.)));
    commit(
        &mut e,
        vec![
            edit(json!({"op":"visibility","name":"s","visible":false})),
            edit(json!({"op":"move","name":"B","x":5.,"y":2.})),
        ],
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((9., 4.))));
    assert_eq!(e.current().shape("D"), Some(Shape::Point((5., 5.))));
    assert_eq!(
        e.current().document().objects["P"].id,
        original.objects["P"].id
    );
    let reopened = Scene::open(e.current().document().clone()).unwrap();
    assert_eq!(reopened.shape("D"), e.current().shape("D"));

    // Coinciding segment endpoints and circle radius hide the numeric
    // dependents; they recover through the incremental DAG when moved back.
    commit(
        &mut e,
        vec![edit(json!({"op":"move","name":"B","x":1.,"y":2.}))],
    );
    for name in ["l", "r", "a", "P", "D"] {
        assert_eq!(e.current().shape(name), None, "{name}");
    }
    assert!(!e
        .current()
        .geometry_diagnostics()
        .iter()
        .any(|(id, _, _)| { *id == original.objects["P"].id }));
    e.undo().unwrap();
    assert_eq!(e.current().shape("P"), Some(Shape::Point((9., 4.))));
}

#[test]
fn typed_edits_preserve_source_and_ids_and_are_atomic() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply(SOURCE)]);
    let original = e.current().document().clone();
    let rev = e.revision();
    let cmd = || edit(json!({"op":"setScalar","name":"a","expression":"l + ax"}));
    commit(&mut e, vec![cmd()]);
    assert_eq!(e.current().document(), &original);
    assert_eq!(e.revision(), rev);
    let scalar = || edit(json!({"op":"setScalar","name":"a","expression":"l + ax + 2"}));
    e.edit(vec![scalar()], true, |draft, _| {
        assert_eq!(draft.shape("P"), Some(Shape::Point((9., 3.))));
        Ok(())
    })
    .unwrap();
    assert_eq!(e.current().document(), &original);
    commit(
        &mut e,
        vec![
            scalar(),
            edit(json!({"op":"setExpressionPoint","name":"P","expressions":["a * 2","b / 2"]})),
        ],
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((12., 3.))));
    assert_eq!(e.current().document().objects, original.objects);
    assert!(e
        .current()
        .document()
        .source
        .contains("P = point( a * 2 , b / 2 ) # computed\r\n"));
    assert!(e
        .current()
        .document()
        .source
        .contains("a = scalar( l + ax + 2 ) # editable\r\n"));
    reject(
        &mut e,
        vec![
            edit(json!({"op":"setExpressionPoint","name":"P","expressions":["ax","ay"]})),
            edit(json!({"op":"setScalar","name":"a","expression":"P"})),
        ],
    );
    reject(
        &mut e,
        vec![edit(
            json!({"op":"setScalar","name":"a","expression":"l\nB=(0,0)"}),
        )],
    );
    reject(
        &mut e,
        vec![edit(json!({"op":"setScalar","name":"r","expression":"1"}))],
    );
    reject(
        &mut e,
        vec![edit(json!({"op":"move","name":"P","x":2.,"y":3.}))],
    );
    commit(
        &mut e,
        vec![edit(json!({"op":"lock","name":"P","locked":true}))],
    );
    reject(
        &mut e,
        vec![edit(
            json!({"op":"setExpressionPoint","name":"P","expressions":["1","2"]}),
        )],
    );
    reject(&mut e, vec![apply(&SOURCE.replace("a + r", "a + 2"))]);
    // Locked definition, not a frozen result: changing an input still updates P.
    commit(
        &mut e,
        vec![edit(json!({"op":"move","name":"A","x":2.,"y":2.}))],
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((12., 2.))));
}

#[test]
fn expression_point_range_domain_and_cycles_fail_safely() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply("a=slider(2,0,5,1)\nP=point(5000*a,1/a)\nA=(0,0)\ns=segment(A,P)\nk=length(s)\nb=scalar(k+1)\n")]);
    let original = e.current().document().clone();
    assert_eq!(e.current().shape("P"), Some(Shape::Point((10000., 0.5))));
    for (value, code) in [(3., "expression_point_range"), (0., "division_by_zero")] {
        commit(
            &mut e,
            vec![edit(json!({"op":"setSlider","name":"a","value":value}))],
        );
        for name in ["P", "s", "k", "b"] {
            assert_eq!(e.current().shape(name), None, "{name}");
        }
        assert_eq!(
            e.current().geometry_diagnostics(),
            vec![(original.objects["P"].id, 2, code)]
        );
    }
    commit(
        &mut e,
        vec![edit(json!({"op":"setSlider","name":"a","value":1.}))],
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((5000., 1.))));
    reject(
        &mut e,
        vec![edit(
            json!({"op":"setExpressionPoint","name":"P","expressions":["b","0"]}),
        )],
    );
    reject(
        &mut e,
        vec![apply("A=(0,0)\nP=point(a,1)\ns=segment(A,P)\na=length(s)")],
    );
    reject(&mut e, vec![apply("A=(0,0)\na=radius(A)")]);
}

#[test]
fn nonrigid_selection_rejects_moves_arrangement_and_pastes_in_place() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply(SOURCE)]);
    reject(
        &mut e,
        vec![edit(
            json!({"op":"translate","names":["A","D"],"delta":[1,1]}),
        )],
    );
    reject(
        &mut e,
        vec![edit(
            json!({"op":"arrange","names":["A","D"],"mode":"left"}),
        )],
    );
    // Unrelated/free inputs remain draggable even with nonrigid descendants.
    commit(
        &mut e,
        vec![edit(json!({"op":"translate","names":["A"],"delta":[0,1]}))],
    );
    assert_eq!(e.current().shape("A"), Some(Shape::Point((1., 3.))));
    let payload = e.current().copy(&["D".into()]).unwrap();
    let names = e.current().paste_names(&payload).unwrap();
    assert_eq!(
        e.current()
            .effective_paste_offset(&payload, (2., 3.))
            .unwrap(),
        (0., 0.)
    );
    let original = e.current().document().clone();
    let shape = e.current().shape("D");
    commit(
        &mut e,
        vec![Edit::Paste {
            payload,
            offset: (2., 3.),
        }],
    );
    assert_eq!(e.current().shape(&names["D"]), shape);
    assert_eq!(e.current().shape(&names["A"]), e.current().shape("A"));
    assert_ne!(
        e.current().document().objects[&names["D"]].id,
        original.objects["D"].id
    );
    assert!(e
        .current()
        .document()
        .source
        .contains("point( a_2 + r_2 , b_2 / 2 )"));
    e.undo().unwrap();
    assert_eq!(e.current().document(), &original);
    let payload = e.current().copy(&["A".into()]).unwrap();
    assert_eq!(
        e.current()
            .effective_paste_offset(&payload, (2., 3.))
            .unwrap(),
        (2., 3.)
    );
    commit(
        &mut e,
        vec![Edit::Paste {
            payload,
            offset: (2., 3.),
        }],
    );
    assert_eq!(e.current().shape("A_2"), Some(Shape::Point((3., 6.))));
}

#[test]
fn geometry_value_curve_is_nonrigid_and_fragments_remap_all_references() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply("O=(0,0)\nA=(2,1)\nx_a=xcoord(A)\ncs=coords(O,-4,4,-4,4,1,1)\nf=plot(cs,x_a*x,-3,3)\nP=point(x_a,1)\n")]);
    let old_id = e.current().document().objects["x_a"].id;
    reject(
        &mut e,
        vec![edit(json!({"op":"translate","names":["f"],"delta":[1,0]}))],
    );
    reject(
        &mut e,
        vec![edit(
            json!({"op":"arrange","names":["A","f"],"mode":"left"}),
        )],
    );
    let payload = e.current().copy(&["f".into()]).unwrap();
    assert_eq!(
        e.current()
            .effective_paste_offset(&payload, (1., 2.))
            .unwrap(),
        (0., 0.)
    );
    // Rebinding a numeric getter keeps its stable identity and rewrites both
    // typed expression references; bound plot x must not be renamed.
    commit(
        &mut e,
        vec![edit(json!({"op":"rename","name":"x_a","to":"u"}))],
    );
    assert_eq!(e.current().document().objects["u"].id, old_id);
    assert!(e.current().document().source.contains("plot(cs,u*x,-3,3)"));
    assert!(e.current().document().source.contains("point(u,1)"));
    commit(
        &mut e,
        vec![edit(json!({"op":"move","name":"A","x":3.,"y":1.}))],
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((3., 1.))));
    let donor = e.current().document().clone();
    commit(&mut e, vec![Edit::AppendDocument { document: donor }]);
    assert_eq!(e.current().shape("P_2"), Some(Shape::Point((3., 1.))));
    assert!(e.current().document().source.contains("u_2=xcoord(A_2)"));
    assert!(e
        .current()
        .document()
        .source
        .contains("plot(cs_2,u_2*x,-3,3)"));
}
