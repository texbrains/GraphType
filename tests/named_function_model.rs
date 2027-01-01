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

const SOURCE: &str = "# forward callable references\r\n\
    P = point(f(3), s)\r\n\
    s = scalar( f(2) + f(1) )\r\n\
    f = function(x, b*x + 1 ) # captured closure\r\n\
    b = scalar(a + 1)\r\n\
    a = xcoord(A)\r\n\
    A = (2,1)\r\n\
    O = (0,0)\r\n\
    cs = coords(O,-30,30,-30,30,1,1)\r\n\
    g = plot(cs,f(x),-3,3)\r\n";

#[test]
fn closure_changes_invalidate_calls_on_incremental_move_and_source_edit() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply(SOURCE)]);
    let original = e.current().document().clone();
    assert_eq!(e.current().shape("f"), Some(Shape::FunctionDefinition));
    assert_eq!(e.current().shape("P"), Some(Shape::Point((10., 11.))));
    assert_eq!(e.current().shape("g"), Some(Shape::Function));
    let old_bound = e.current().bound_function("f").unwrap();

    // Free point moves use the incremental dependency plan, not source recompile.
    commit(
        &mut e,
        vec![edit(json!({"op":"move","name":"A","x":3.,"y":1.}))],
    );
    assert_eq!(e.current().shape("f"), Some(Shape::FunctionDefinition));
    assert_eq!(e.current().shape("P"), Some(Shape::Point((13., 14.))));
    assert_ne!(old_bound, e.current().bound_function("f").unwrap());
    let captured = e.current().bound_function("f").unwrap();

    // A scalar source edit follows the cold evaluation cache path. The marker
    // is unchanged, but the function captures must invalidate every caller.
    commit(
        &mut e,
        vec![edit(
            json!({"op":"setScalar","name":"b","expression":"a+2"}),
        )],
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((16., 17.))));
    assert_ne!(captured, e.current().bound_function("f").unwrap());
    let before_edit = e.current().document().clone();
    let revision = e.revision();
    let body = || edit(json!({"op":"setFunction","name":"f","expression":"2*b*x"}));
    e.edit(vec![body()], true, |draft, _| {
        assert_eq!(draft.shape("P"), Some(Shape::Point((30., 30.))));
        assert_eq!(draft.document().objects, original.objects);
        Ok(())
    })
    .unwrap();
    assert_eq!(e.current().document(), &before_edit);
    assert_eq!(e.revision(), revision);
    commit(&mut e, vec![body()]);
    assert_eq!(e.current().shape("P"), Some(Shape::Point((30., 30.))));
    assert_eq!(e.current().document().objects, original.objects);
    assert!(e
        .current()
        .document()
        .source
        .contains("f = function(x, 2*b*x ) # captured closure\r\n"));
    let reopened = Scene::open(e.current().document().clone()).unwrap();
    assert_eq!(reopened.shape("P"), e.current().shape("P"));
    assert_eq!(
        reopened.bound_function("f"),
        e.current().bound_function("f")
    );
    commit(&mut e, vec![body()]);
    assert_eq!(e.revision(), revision + 1);
    e.undo().unwrap();
    assert_eq!(e.current().shape("P"), Some(Shape::Point((16., 17.))));
    e.redo().unwrap();
    assert_eq!(e.current().shape("P"), Some(Shape::Point((30., 30.))));
}

#[test]
fn undefined_capture_and_call_domain_recover_without_stale_closure() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply("a=slider(1,0,3,1)\nb=scalar(1/a)\nf=function(x,b/(x-2))\ns=scalar(f(1))\nP=point(s,f(3))\n")]);
    let before = e.current().document().clone();
    assert_eq!(e.current().shape("P"), Some(Shape::Point((-1., 1.))));
    commit(
        &mut e,
        vec![edit(json!({"op":"setSlider","name":"a","value":0.}))],
    );
    assert!(e.current().bound_function("f").is_none());
    for name in ["b", "f", "s", "P"] {
        assert_eq!(e.current().shape(name), None, "{name}");
    }
    assert_eq!(
        e.current().geometry_diagnostics(),
        vec![(before.objects["b"].id, 2, "division_by_zero")]
    );
    commit(
        &mut e,
        vec![edit(json!({"op":"setSlider","name":"a","value":2.}))],
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((-0.5, 0.5))));
    // A closure can be valid as a function definition while a specific call
    // has no value. Report that error at the caller, not at the definition.
    commit(
        &mut e,
        vec![edit(
            json!({"op":"setScalar","name":"s","expression":"f(2)"}),
        )],
    );
    assert!(e.current().bound_function("f").is_some());
    assert_eq!(e.current().shape("P"), None);
    assert_eq!(
        e.current().geometry_diagnostics(),
        vec![(before.objects["s"].id, 4, "division_by_zero")]
    );
    commit(
        &mut e,
        vec![edit(
            json!({"op":"setFunction","name":"f","expression":"b*x"}),
        )],
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((1., 1.5))));
}

#[test]
fn function_edit_lock_copy_rename_and_rigid_closure_rules() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply(SOURCE)]);
    let id = e.current().document().objects["f"].id;
    reject(
        &mut e,
        vec![edit(
            json!({"op":"setFunction","name":"f","expression":"f(x)"}),
        )],
    );
    reject(
        &mut e,
        vec![edit(
            json!({"op":"setFunction","name":"f","expression":"s+x"}),
        )],
    );
    reject(
        &mut e,
        vec![edit(
            json!({"op":"setFunction","name":"f","expression":"x\nA=(0,0)"}),
        )],
    );
    reject(
        &mut e,
        vec![edit(
            json!({"op":"setFunction","name":"s","expression":"x"}),
        )],
    );
    reject(
        &mut e,
        vec![edit(json!({"op":"translate","names":["g"],"delta":[1,2]}))],
    );
    commit(
        &mut e,
        vec![edit(json!({"op":"lock","name":"f","locked":true}))],
    );
    reject(
        &mut e,
        vec![edit(
            json!({"op":"setFunction","name":"f","expression":"x"}),
        )],
    );
    reject(&mut e, vec![apply(&SOURCE.replace("b*x + 1", "x"))]);
    // A locked definition can still reflect changing scalar captures.
    commit(
        &mut e,
        vec![edit(json!({"op":"move","name":"A","x":3.,"y":1.}))],
    );
    assert_eq!(e.current().shape("P"), Some(Shape::Point((13., 14.))));
    commit(
        &mut e,
        vec![
            edit(json!({"op":"lock","name":"f","locked":false})),
            edit(json!({"op":"rename","name":"f","to":"h"})),
        ],
    );
    assert_eq!(e.current().document().objects["h"].id, id);
    assert!(e.current().document().source.contains("point(h(3), s)"));
    assert!(e.current().document().source.contains("plot(cs,h(x),-3,3)"));
    let payload = e.current().copy(&["P".into(), "g".into()]).unwrap();
    let (names, offset) = e.current().paste_plan(&payload, (1., 3.)).unwrap();
    assert_eq!(offset, (0., 0.));
    let before = e.current().document().clone();
    commit(
        &mut e,
        vec![Edit::Paste {
            payload,
            offset: (1., 3.),
        }],
    );
    assert_eq!(e.current().shape(&names["P"]), e.current().shape("P"));
    assert!(e.current().bound_function(&names["h"]).is_some());
    assert!(e.current().document().source.contains("point(h_2(3), s_2)"));
    assert!(e
        .current()
        .document()
        .source
        .contains("plot(cs_2,h_2(x),-3,3)"));
    e.undo().unwrap();
    assert_eq!(e.current().document(), &before);
    commit(&mut e, vec![Edit::AppendDocument { document: before }]);
    assert_eq!(e.current().shape("P_2"), Some(Shape::Point((13., 14.))));
    assert!(e
        .current()
        .document()
        .source
        .contains("function(x, b_2*x + 1 )"));
}
