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
fn incline_force_vectors_balance_and_annotations_track_renamed_arrows() {
    let mut editor = drawing(include_str!("../examples/incline.txt"));
    let vector = |name| {
        let Some(Shape::Arrow([tail, tip])) = editor.current().shape(name) else {
            panic!("missing force {name}");
        };
        assert_eq!(tail, (4., 2.));
        (tip.0 - tail.0, tip.1 - tail.1)
    };
    let (w, n, f) = (vector("weight"), vector("normal"), vector("friction"));
    assert_eq!(w, (0., -3.));
    assert!((2. * n.0 + n.1).abs() < 1e-12);
    assert!((f.0 - 2. * f.1).abs() < 1e-12);
    assert!((w.0 + n.0 + f.0).hypot(w.1 + n.1 + f.1) < 1e-12);
    commit(
        &mut editor,
        vec![
            Edit::Label {
                name: "n".into(),
                offset: Some((20., -22.)),
            },
            Edit::Rename {
                name: "normal".into(),
                to: "reaction".into(),
            },
            move_to("Q", 2., 6.),
        ],
    );
    let scene = editor.current();
    assert_eq!(scene.shape("n"), Some(Shape::Formula((3., 4.))));
    assert_eq!(scene.document().objects["n"].offset, Some((20., -22.)));
    assert!(scene.document().source.contains("formula(reaction,"));
    let mut invalid = scene.document().clone();
    invalid.objects.get_mut("reaction").unwrap().offset = Some((0., 0.));
    assert!(Scene::open(invalid).is_err());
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

fn move_to(name: &str, x: f64, y: f64) -> Edit {
    Edit::Move {
        name: name.into(),
        x,
        y,
    }
}

fn check_recomputed(scene: &Scene) {
    let reopened = Scene::open(scene.document().clone()).unwrap();
    assert_eq!(scene.declarations(), reopened.declarations());
    for d in reopened.declarations() {
        assert_eq!(scene.shape(&d.name), reopened.shape(&d.name), "{}", d.name);
    }
}

#[test]
fn drag_updates_both_paths_to_a_shared_dependent_in_dependency_order() {
    let mut editor = drawing(
        "c=circle(M,N)\ns=segment(N,M)\nN=midpoint(U,V)\nU=midpoint(A,B)\nV=midpoint(A,U)\nM=midpoint(A,A)\nB=(8,4)\nA=(0,0)\nX=(1,3)\nY=midpoint(B,X)"
    );
    let untouched = editor.current().shape("Y");
    for (x, y) in [(8., 4.), (-15.5, 1.25), (0., 0.)] {
        let trial = editor
            .edit(vec![move_to("A", x, y)], true, |draft, _| {
                check_recomputed(draft);
                Ok(draft.document().clone())
            })
            .unwrap();
        commit(&mut editor, vec![move_to("A", x, y)]);
        check_recomputed(editor.current());
        assert_eq!(editor.current().document(), &trial);
        assert_eq!(editor.current().shape("Y"), untouched);
    }
}

#[test]
fn repeated_moves_track_utf8_offsets_across_rename_history_and_failed_batches() {
    let source = "# 坐标\r\nA = ( 1 , +2.0 ) # A\r\nM=midpoint(A,B)\r\nB=(3,4)\r\n";
    let mut editor = drawing(source);
    commit(
        &mut editor,
        vec![
            move_to("A", -9999.25, 2.),
            move_to("B", 101.5, -8.),
            move_to("A", 0., 2.),
        ],
    );
    let first = editor.current().document().clone();
    assert_eq!(
        first.source,
        "# 坐标\r\nA = ( 0 , +2.0 ) # A\r\nM=midpoint(A,B)\r\nB=(101.5,-8)\r\n"
    );
    commit(
        &mut editor,
        vec![
            Edit::Rename {
                name: "A".into(),
                to: "Origin".into(),
            },
            move_to("Origin", -1., 0.),
            move_to("B", 1., 1.),
        ],
    );
    let second = editor.current().document().clone();
    assert_eq!(
        second.source,
        "# 坐标\r\nOrigin = ( -1 , 0 ) # A\r\nM=midpoint(Origin,B)\r\nB=(1,1)\r\n"
    );
    assert_eq!(first.objects["A"], second.objects["Origin"]);
    editor.undo().unwrap();
    assert_eq!(editor.current().document(), &first);
    let failed = vec![move_to("A", 100., 200.), move_to("B", 3., f64::NAN)];
    assert!(editor.edit(failed, false, |_, _| Ok(())).is_err());
    assert_eq!(editor.current().document(), &first);
    editor.redo().unwrap();
    assert_eq!(editor.current().document(), &second);
    commit(
        &mut editor,
        vec![move_to("Origin", 5.125, 7.), move_to("B", 3., 4.)],
    );
    check_recomputed(editor.current());
    assert_eq!(
        editor.current().shape("M"),
        Some(Shape::Point((4.0625, 5.5)))
    );
    editor.undo().unwrap();
    editor.undo().unwrap();
    commit(
        &mut editor,
        vec![move_to("A", 1., 2.), move_to("B", 3., 4.)],
    );
    assert_eq!(editor.current().document().source, source);
    check_recomputed(editor.current());
}
