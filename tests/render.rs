use graphtype::{render, Edit, Editor, Frame, Scene};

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
