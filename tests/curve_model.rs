use graphtype::{Edit, Editor, Kind, Scene, Shape};
use serde_json::json;

fn apply(source: &str) -> Edit {
    Edit::Apply {
        source: source.into(),
    }
}

fn commit(editor: &mut Editor, edits: Vec<Edit>) {
    editor.edit(edits, false, |_, _| Ok(())).unwrap();
}

fn slider(value: f64) -> Edit {
    Edit::SetSlider {
        name: "a".into(),
        value,
    }
}

fn curve(name: &str, expressions: &[&str], domain: [f64; 2]) -> Edit {
    Edit::SetCurve {
        name: name.into(),
        expressions: expressions.iter().map(|s| (*s).into()).collect(),
        domain,
    }
}

const SOURCE: &str = "# named curves and a parameter\r\n\
    f = plot(cs, b * sin(x), -6, 6) # explicit\r\n\
    g = parametric(cs, b * cos(t), b * sin(t), 0, 6.25) # parametric\r\n\
    h = polar(cs, b + cos(theta), 0, 6.25) # polar\r\n\
    L = curvelabel(P, g) # equation stays editable\r\n\
    a = slider( 1.000 , -2, 4, 0.25) # original token\r\n\
    b = scalar(1/(a-2))\r\n\
    O = (0, 0)\r\n\
    P = (2, 3)\r\n\
    cs = coords(O, -6, 6, -4, 4, 1, 1)\r\n";

#[test]
fn slider_preview_commit_and_recovery_preserve_revision_ids_and_frame() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply(SOURCE)]);
    let original = e.current().document().clone();
    let frame = e.current().frame();
    let revision = e.revision();
    assert_eq!(e.current().shape("a"), Some(Shape::Scalar(1.)));
    assert_eq!(e.current().shape("b"), Some(Shape::Scalar(-1.)));
    for name in ["f", "g", "h"] {
        assert_eq!(e.current().shape(name), Some(Shape::Function));
    }
    assert_eq!(e.current().shape("L"), Some(Shape::Formula((2., 3.))));
    // A no-op typed command preserves decimal spelling and does not make
    // another history entry. Use real serde op names, not just direct enums.
    commit(
        &mut e,
        vec![serde_json::from_value(json!({"op":"setSlider","name":"a","value":1.})).unwrap()],
    );
    assert_eq!(e.current().document(), &original);
    assert_eq!(e.revision(), revision);
    for value in [1.125, 1.5, 1.875] {
        e.edit(vec![slider(value)], true, |draft, _| {
            assert_eq!(draft.shape("a"), Some(Shape::Scalar(value)));
            assert_eq!(draft.shape("b"), Some(Shape::Scalar(1. / (value - 2.))));
            assert_eq!(draft.shape("g"), Some(Shape::Function));
            assert_eq!(draft.frame(), frame);
            assert_eq!(draft.document().objects, original.objects);
            Ok(())
        })
        .unwrap();
        assert_eq!(e.current().document(), &original);
        assert_eq!(e.revision(), revision);
    }
    // A slider can make the dependent expression undefined. Curve definition
    // labels still retain their anchor and can be edited while graphics hide.
    let preview = e
        .edit(vec![slider(2.)], true, |draft, _| {
            assert_eq!(draft.shape("a"), Some(Shape::Scalar(2.)));
            for name in ["b", "f", "g", "h"] {
                assert_eq!(draft.shape(name), None);
            }
            assert_eq!(draft.shape("L"), Some(Shape::Formula((2., 3.))));
            assert_eq!(
                draft.geometry_diagnostics(),
                vec![(original.objects["b"].id, 7, "division_by_zero")]
            );
            Ok(draft.document().clone())
        })
        .unwrap();
    assert_eq!(e.current().document(), &original);
    commit(&mut e, vec![slider(2.)]);
    assert_eq!(e.current().document(), &preview);
    assert_eq!(e.current().frame(), frame);
    assert_eq!(e.revision(), revision + 1);
    assert_eq!(e.current().document().source, SOURCE.replace("1.000", "2"));
    let reopened = Scene::open(preview).unwrap();
    assert_eq!(reopened.shape("g"), None);
    assert_eq!(reopened.shape("L"), Some(Shape::Formula((2., 3.))));
    e.undo().unwrap();
    assert_eq!(e.current().document(), &original);
    assert_eq!(e.current().shape("g"), Some(Shape::Function));
    // Exact typed values need not be on the step lattice, and endpoints are
    // inclusive. The UI drag policy, not the source engine, snaps to step.
    commit(&mut e, vec![slider(1.125)]);
    assert_eq!(e.current().shape("a"), Some(Shape::Scalar(1.125)));
    commit(&mut e, vec![slider(4.)]);
    assert_eq!(e.current().shape("a"), Some(Shape::Scalar(4.)));
    commit(
        &mut e,
        vec![Edit::Move {
            name: "O".into(),
            x: 1.,
            y: 1.,
        }],
    );
    let explicit = e
        .current()
        .document()
        .frame
        .expect("frozen frame after point move");
    commit(&mut e, vec![slider(-2.)]);
    assert_eq!(e.current().document().frame, Some(explicit));
    assert_eq!(e.current().shape("a"), Some(Shape::Scalar(-2.)));
}

#[test]
fn curve_edit_preserves_labels_style_source_and_dependency_closure() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply(SOURCE)]);
    commit(
        &mut e,
        vec![
            serde_json::from_value(
                json!({"op":"style","name":"g","color":"#993388","width":3.5,"dash":"dashed"}),
            )
            .unwrap(),
            serde_json::from_value(
                json!({"op":"style","name":"L","color":"#123456","fontSize":26.}),
            )
            .unwrap(),
            Edit::Label {
                name: "L".into(),
                offset: Some((10., -5.)),
            },
        ],
    );
    let original = e.current().document().clone();
    let frame = e.current().frame();
    let revision = e.revision();
    commit(
        &mut e,
        vec![curve("g", &["b * cos(t)", "b * sin(t)"], [0., 6.25])],
    );
    assert_eq!(e.current().document(), &original);
    assert_eq!(e.revision(), revision);
    let preview = e
        .edit(
            vec![curve("g", &["a * cos(t)", "a * sin(t)"], [-1., 1.])],
            true,
            |draft, _| {
                assert_eq!(draft.shape("g"), Some(Shape::Function));
                assert_eq!(draft.shape("L"), Some(Shape::Formula((2., 3.))));
                assert_eq!(draft.document().objects, original.objects);
                Ok(draft.document().clone())
            },
        )
        .unwrap();
    assert_eq!(e.current().document(), &original);
    commit(&mut e,vec![serde_json::from_value(json!({"op":"setCurve","name":"g","expressions":["a * cos(t)","a * sin(t)"],"domain":[-1.,1.]})).unwrap()]);
    assert_eq!(e.current().document(), &preview);
    assert_eq!(e.revision(), revision + 1);
    assert_eq!(e.current().frame(), frame);
    assert_eq!(
        preview.source,
        SOURCE.replace(
            "b * cos(t), b * sin(t), 0, 6.25",
            "a * cos(t), a * sin(t), -1, 1"
        )
    );
    let decl = e
        .current()
        .declarations()
        .iter()
        .find(|d| d.name == "g")
        .unwrap();
    let Kind::Parametric { inputs, domain, .. } = &decl.kind else {
        panic!("changed kind")
    };
    assert_eq!(inputs, &["cs", "a", "a"]);
    assert_eq!(*domain, [-1., 1.]);
    assert!(!e.current().dependents("b").unwrap().contains(&"g".into()));
    let reopened = Scene::open(preview.clone()).unwrap();
    assert_eq!(reopened.document(), &preview);
    commit(
        &mut e,
        vec![Edit::Rename {
            name: "g".into(),
            to: "curveNew".into(),
        }],
    );
    assert!(e
        .current()
        .document()
        .source
        .contains("curvelabel(P, curveNew)"));
    assert_eq!(
        e.current().document().objects["curveNew"].id,
        preview.objects["g"].id
    );
    assert_eq!(
        e.current().document().objects["L"].id,
        preview.objects["L"].id
    );
    e.undo().unwrap();
    assert_eq!(e.current().document(), &preview);

    // Equation label closure includes the curve and scalar input for copy,
    // but dragging the label's construction affects only its anchor.
    let payload = e.current().copy(&["L".into()]).unwrap();
    assert_eq!(
        payload.objects.keys().cloned().collect::<Vec<_>>(),
        ["L", "O", "P", "a", "cs", "g"]
    );
    commit(
        &mut e,
        vec![Edit::Translate {
            names: vec!["L".into()],
            delta: (1., -1.),
        }],
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((3., 2.))));
    assert_eq!(e.current().shape("O"), Some(Shape::Point((0., 0.))));
    assert_eq!(e.current().shape("L"), Some(Shape::Formula((3., 2.))));
    e.undo().unwrap();
    assert_eq!(e.current().document(), &preview);
    let names = e.current().paste_names(&payload).unwrap();
    commit(
        &mut e,
        vec![Edit::Paste {
            payload,
            offset: (10., -5.),
        }],
    );
    assert_eq!(
        e.current().shape(&names["L"]),
        Some(Shape::Formula((12., -2.)))
    );
    assert_eq!(e.current().shape(&names["a"]), Some(Shape::Scalar(1.)));
    assert_eq!(e.current().shape(&names["g"]), Some(Shape::Function));
    assert!(e
        .current()
        .document()
        .source
        .contains("curvelabel(P_2, g_2)"));
    assert!(e
        .current()
        .document()
        .source
        .contains("parametric(cs_2, a_2 * cos(t), a_2 * sin(t), -1, 1)"));
    assert_eq!(
        e.current().document().objects[&names["L"]].offset,
        Some((10., -5.))
    );
    e.undo().unwrap();
    assert_eq!(e.current().document(), &preview);
    commit(
        &mut e,
        vec![Edit::AppendDocument {
            document: preview.clone(),
        }],
    );
    assert_eq!(
        e.current().document().objects.len(),
        2 * preview.objects.len()
    );
    for name in ["f_2", "g_2", "h_2"] {
        assert_eq!(e.current().shape(name), Some(Shape::Function));
    }
    assert_eq!(e.current().shape("L_2"), Some(Shape::Formula((2., 3.))));
    assert!(e
        .current()
        .document()
        .source
        .contains("polar(cs_2, b_2 + cos(theta), 0, 6.25)"));
    assert!(e
        .current()
        .document()
        .source
        .contains("curvelabel(P_2, g_2)"));
    assert_eq!(
        e.current().document().objects["L_2"].offset,
        preview.objects["L"].offset
    );
    e.undo().unwrap();
    assert_eq!(e.current().document(), &preview);
    // The one-expression forms use the same operation and preserve declaration kind.
    commit(
        &mut e,
        vec![
            curve("f", &["a*x"], [-2., 2.]),
            curve("h", &["a + sin(theta)"], [0., 3.]),
        ],
    );
    assert!(e
        .current()
        .document()
        .source
        .contains("plot(cs, a*x, -2, 2) # explicit"));
    assert!(e
        .current()
        .document()
        .source
        .contains("polar(cs, a + sin(theta), 0, 3) # polar"));
    assert_eq!(e.current().document().objects, original.objects);
}

#[test]
fn invalid_or_locked_numeric_controls_are_atomic() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply(SOURCE)]);
    let old = e.current().document().clone();
    let revision = e.revision();
    for edit in [
        slider(f64::NAN),
        slider(f64::INFINITY),
        slider(-3.),
        slider(4.01),
        Edit::SetSlider {
            name: "b".into(),
            value: 2.,
        },
        curve("g", &["a"], [0., 1.]),
        curve("g", &["a", "2", "3"], [0., 1.]),
        curve("f", &["a", "b"], [0., 1.]),
        curve("h", &["a"], [1., 0.]),
        curve("f", &["missing*x"], [0., 1.]),
        curve("f", &["sqrt("], [0., 1.]),
        curve("f", &["1)\nX=(9,9)"], [0., 1.]),
        curve("L", &["a"], [0., 1.]),
        serde_json::from_value(json!({"op":"style","name":"a","width":3.})).unwrap(),
    ] {
        assert!(e.edit(vec![edit], false, |_, _| Ok(())).is_err());
        assert_eq!(e.current().document(), &old);
        assert_eq!(e.revision(), revision);
    }
    // Local mathematical parameter names are allowed for unrelated scalar
    // declarations, but a rename must never capture an existing reference
    // by rewriting it as the curve-local parameter.
    for (name, to) in [("b", "t"), ("b", "theta")] {
        assert!(e
            .edit(
                vec![Edit::Rename {
                    name: name.into(),
                    to: to.into()
                }],
                false,
                |_, _| Ok(())
            )
            .is_err());
        assert_eq!(e.current().document(), &old);
        assert_eq!(e.revision(), revision);
    }
    // One invalid operation rolls back all preceding edits in a batch.
    assert!(e
        .edit(
            vec![slider(1.5), curve("f", &["unknown"], [0., 1.])],
            false,
            |_, _| Ok(())
        )
        .is_err());
    assert_eq!(e.current().document(), &old);
    commit(
        &mut e,
        vec![
            Edit::Lock {
                name: "a".into(),
                locked: true,
            },
            Edit::Lock {
                name: "g".into(),
                locked: true,
            },
        ],
    );
    let locked = e.current().document().clone();
    let revision = e.revision();
    assert!(e.edit(vec![slider(1.5)], true, |_, _| Ok(())).is_err());
    assert!(e
        .edit(
            vec![curve("g", &["a", "a"], [0., 1.])],
            false,
            |_, _| Ok(())
        )
        .is_err());
    assert_eq!(e.current().document(), &locked);
    assert_eq!(e.revision(), revision);
}
