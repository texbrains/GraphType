use graphtype::{render, DisplayList, Edit, Editor, Frame, Scene};

fn scene(source: &str) -> Editor {
    let mut editor = Editor::default();
    editor
        .edit(
            vec![Edit::Apply {
                source: source.into(),
            }],
            false,
            |_, _| Ok(()),
        )
        .unwrap();
    editor
}

#[test]
fn placement_drag_and_reopen_keep_the_page_until_fit() {
    let mut editor = Editor::default();
    let page = editor.current().frame();
    let add = Edit::Append {
        source: "A=(0,0)\nB=(1,1)\nc=circle(A,B)".into(),
    };
    editor.edit(vec![add], false, |_, _| Ok(())).unwrap();
    assert_eq!(editor.current().frame(), page);
    let drag = || {
        vec![Edit::Move {
            name: "A".into(),
            x: -1.0,
            y: 0.5,
        }]
    };
    let preview = editor.edit(drag(), true, |draft, _| render(draft)).unwrap();
    let final_picture = editor
        .edit(drag(), false, |draft, _| render(draft))
        .unwrap();
    assert_eq!(preview.svg, final_picture.svg);
    assert_eq!(final_picture.frame, page);
    assert_eq!(page.project((1., 1.)), (550., 220.));

    let bytes = serde_json::to_vec(editor.current().document()).unwrap();
    let reopened = Scene::open(serde_json::from_slice(&bytes).unwrap()).unwrap();
    assert_eq!(render(&reopened).unwrap().svg, final_picture.svg);
    editor.edit(vec![Edit::Fit], false, |_, _| Ok(())).unwrap();
    assert_ne!(editor.current().frame(), page);
    editor.undo().unwrap();
    assert_eq!(render(editor.current()).unwrap().svg, final_picture.svg);
}

#[test]
fn invalid_projection_cannot_commit_a_corrupt_drawing() {
    let mut editor = Editor::default();
    let tiny = Edit::Apply {
        source: "X=(0,0)\nY=(1e-312,1e-312)".into(),
    };
    assert!(editor.edit(vec![tiny], false, |s, _| render(s)).is_err());
    assert!(!editor.can_undo());
    let mut doc = editor.current().document().clone();
    doc.frame = Some(Frame {
        center: (0., 0.),
        scale: 0.,
    });
    assert!(Scene::open(doc).is_err());
}

#[test]
fn example_rebuilds_both_circles_after_collinearity() {
    let mut editor = scene(include_str!("../examples/triangle.txt"));
    let original = render(editor.current()).unwrap();
    assert!(original.warnings.is_empty());
    assert_eq!(original.svg.matches("<circle ").count(), 5);
    let drag = Edit::Move {
        name: "C".into(),
        x: 2.,
        y: 0.,
    };
    let flattened = editor.edit(vec![drag], false, |s, _| render(s)).unwrap();
    assert_eq!(flattened.svg.matches("<circle ").count(), 3);
    assert_eq!(flattened.warnings.len(), 3);
    editor.undo().unwrap();
    assert_eq!(render(editor.current()).unwrap().svg, original.svg);
}

fn move_to(name: &str, x: f64, y: f64) -> Edit {
    Edit::Move {
        name: name.into(),
        x,
        y,
    }
}

fn update(editor: &mut Editor, previous: &DisplayList, edit: Edit) -> DisplayList {
    let list = editor
        .edit(vec![edit], false, |s, _| {
            DisplayList::build(s, Some(previous))
        })
        .unwrap();
    let full = render(editor.current()).unwrap();
    assert_eq!(list.frame, full.frame);
    assert_eq!(list.warnings, full.warnings);
    assert_eq!(list.svg(), full.svg);
    list
}

#[test]
fn moving_the_first_point_reflows_later_labels_beyond_its_direct_neighbors() {
    let mut editor = Editor::default();
    // Append preserves the initial scale of 100 px per unit. Adjacent labels
    // compete for space, but A is 144 px from G, beyond its label search area.
    let row =
        "A=(0,0)\nB=(.24,0)\nC=(.48,0)\nD=(.72,0)\nE=(.96,0)\nF=(1.2,0)\nG=(1.44,0)\nH=(1.68,0)";
    editor
        .edit(vec![Edit::Append { source: row.into() }], false, |_, _| {
            Ok(())
        })
        .unwrap();
    let mut list = DisplayList::build(editor.current(), None).unwrap();
    let id = editor.current().document().objects["G"].id;
    let label = |list: &DisplayList| {
        list.nodes
            .values()
            .find(|n| n.id == id && n.point().is_none())
            .unwrap()
            .offset
    };
    let original = label(&list);
    for y in [1.5, 0., -1.5, 0.] {
        list = update(&mut editor, &list, move_to("A", 0., y));
        if y == 0. {
            assert_eq!(label(&list), original);
        } else {
            assert_ne!(label(&list), original);
        }
    }
}

#[test]
fn incremental_picture_matches_a_full_render_after_structural_edits() {
    let mut editor = scene("A=(0,0)\nB=(4,0)\nM=midpoint(A,B)\nc=circle(M,A)");
    let mut list = DisplayList::build(editor.current(), None).unwrap();
    for edit in [
        move_to("B", 0., 0.),
        move_to("B", 1., 2.),
        Edit::Rename {
            name: "M".into(),
            to: "Center".into(),
        },
        Edit::Style {
            name: "Center".into(),
            color: "#ba3456".into(),
        },
        Edit::Apply {
            source: "B=(1,2)\nA=(0,0)".into(),
        },
        Edit::Fit,
    ] {
        list = update(&mut editor, &list, edit);
    }
}
