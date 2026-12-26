use graphtype::{Circle, Edit, Editor, Scene, Shape};

fn apply(source: &str) -> Edit {
    Edit::Apply {
        source: source.into(),
    }
}

fn commit(editor: &mut Editor, edits: Vec<Edit>) {
    editor.edit(edits, false, |_, _| Ok(())).unwrap();
}

fn drawing(source: &str) -> Editor {
    let mut editor = Editor::default();
    commit(&mut editor, vec![apply(source)]);
    editor
}

#[test]
fn chained_midpoints_recompute_through_collapse_and_recovery() {
    let mut editor = drawing(
        "ring=circle(N,B)\nedge=segment(M,N)\nN=midpoint(A,M)\nM=midpoint(A,B)\nA=(0,0)\nB=(8,0)",
    );
    let move_b = |y| Edit::Move {
        name: "B".into(),
        x: 0.0,
        y,
    };
    let objects = editor.current().document().objects.clone();
    assert_eq!(editor.current().shape("N"), Some(Shape::Point((2.0, 0.0))));

    commit(&mut editor, vec![move_b(0.0)]);
    assert_eq!(editor.current().shape("edge"), None);
    assert_eq!(editor.current().shape("ring"), None);

    commit(&mut editor, vec![move_b(12.0)]);
    assert_eq!(
        editor.current().shape("edge"),
        Some(Shape::Segment([(0.0, 6.0), (0.0, 3.0)]))
    );
    assert_eq!(
        editor.current().shape("ring"),
        Some(Shape::Circle(Circle {
            center: (0.0, 3.0),
            radius: 9.0,
        }))
    );
    assert_eq!(editor.current().document().objects, objects);
}

#[test]
fn explicit_rename_keeps_styled_identity_and_references_after_reopening() {
    let mut editor = drawing("A=(0,0)\nB=(4,0)\nM=midpoint(A,B)\ns=segment(A,M) # M");
    let before = editor.current().document().clone();
    commit(
        &mut editor,
        vec![
            Edit::Style {
                name: "M".into(),
                color: "#4a91BC".into(),
            },
            Edit::Rename {
                name: "M".into(),
                to: "P".into(),
            },
        ],
    );
    let saved = serde_json::to_string(editor.current().document()).unwrap();
    let scene = Scene::open(serde_json::from_str(&saved).unwrap()).unwrap();
    let doc = scene.document();
    assert_eq!(doc.objects["P"].id, before.objects["M"].id);
    assert_eq!(doc.objects["P"].color, "#4a91BC");
    assert_eq!(doc.objects["s"], before.objects["s"]);
    assert!(doc.source.ends_with("P=midpoint(A,B)\ns=segment(A,P) # M"));
    assert_eq!(
        scene.shape("s"),
        Some(Shape::Segment([(0.0, 0.0), (2.0, 0.0)]))
    );

    editor.undo().unwrap();
    assert_eq!(editor.current().document(), &before);
    editor.redo().unwrap();
    assert_eq!(editor.current().document(), doc);
}

#[test]
fn failed_batch_and_failed_presentation_leave_the_redo_branch_intact() {
    let mut editor = drawing("A=(0,0)");
    let before = editor.current().document().clone();
    editor.undo().unwrap();
    let revision = editor.revision();
    let bad_move = Edit::Move {
        name: "M".into(),
        x: 1.0,
        y: 2.0,
    };
    let edits = vec![apply("A=(1,0)\nB=(3,0)\nM=midpoint(A,B)"), bad_move];
    assert!(editor.edit(edits, false, |_, _| Ok(())).is_err());
    let result = editor.edit(vec![apply("X=(2,3)")], false, |draft, original| {
        assert_eq!(draft.shape("X"), Some(Shape::Point((2.0, 3.0))));
        assert!(original.declarations().is_empty());
        Err::<(), _>("Cannot display the drawing.".to_string())
    });
    assert_eq!(result.unwrap_err(), "Cannot display the drawing.");
    assert_eq!(editor.revision(), revision);
    assert!(editor.current().declarations().is_empty());
    assert!(!editor.can_undo());
    editor.redo().unwrap();
    assert_eq!(editor.current().document(), &before);
}

#[test]
fn preview_and_noop_preserve_history_but_a_committed_branch_gets_new_ids() {
    let mut editor = drawing("A=(1,0)");
    commit(&mut editor, vec![apply("A=(1,0)\nB=(2,0)")]);
    let old_id = editor.current().document().objects["B"].id;
    editor.undo().unwrap();
    let revision = editor.revision();
    let branch = || vec![apply("A=(1,0)\nC=(3,0)")];
    let preview = editor
        .edit(branch(), true, |draft, _| Ok(draft.document().clone()))
        .unwrap();
    commit(&mut editor, vec![apply("A=(1,0)")]);
    assert_eq!(editor.revision(), revision);
    assert!(editor.can_redo());

    commit(&mut editor, branch());
    assert_eq!(editor.current().document(), &preview);
    assert_ne!(preview.objects["C"].id, old_id);
    assert!(!editor.can_redo());
    assert!(editor.revision() > revision);
}

#[test]
fn opening_rejects_mismatched_or_corrupt_native_objects() {
    let editor = drawing("A=(0,0)\nB=(2,0)");
    let valid = editor.current().document();
    let mut missing = valid.clone();
    missing.objects.remove("B");
    assert!(Scene::open(missing).is_err());
    let mut wrong_name = valid.clone();
    wrong_name.source = "A=(0,0)\nC=(2,0)".into();
    assert!(Scene::open(wrong_name).is_err());

    for id in [0, valid.objects["A"].id] {
        let mut corrupt = valid.clone();
        corrupt.objects.get_mut("B").unwrap().id = id;
        assert!(Scene::open(corrupt).is_err());
    }
    let mut invalid_color = valid.clone();
    invalid_color.objects.get_mut("A").unwrap().color = "#12345g".into();
    assert!(Scene::open(invalid_color).is_err());
}
