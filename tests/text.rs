use graphtype::{DisplayList, Edit, Editor, Scene, Shape};

fn apply(source: &str) -> Edit {
    Edit::Apply {
        source: source.into(),
    }
}

fn build(scene: &Scene, _: &Scene) -> Result<DisplayList, String> {
    DisplayList::build(scene, None)
}

#[test]
fn text_tracks_its_anchor_and_retains_source_and_offset_through_history() {
    let source = r#"title=text(edge,"edge (#1, #2)\nTime $t$ / ms",240,center,-90,20,1.4) # edge
edge=segment(A,B)
A=(0,0)
B=(4,0)"#;
    let mut editor = Editor::default();
    let initial = editor.edit(vec![apply(source)], false, build).unwrap();
    let original = editor.current().document().clone();
    assert_eq!(
        editor.current().shape("title"),
        Some(Shape::Formula((2., 0.)))
    );
    assert_eq!(editor.current().dependents("edge").unwrap(), ["title"]);
    let id = original.objects["title"].id;
    let label = initial.nodes.values().find(|g| g.id == id).unwrap();
    let [left, top, right, bottom] = label.paint_bounds();
    assert!(right - left < bottom - top);
    let moved = editor
        .edit(
            vec![
                Edit::Rename {
                    name: "edge".into(),
                    to: "axis".into(),
                },
                Edit::Move {
                    name: "B".into(),
                    x: 6.,
                    y: 2.,
                },
                Edit::Label {
                    name: "title".into(),
                    offset: Some((0., 42.)),
                },
            ],
            false,
            build,
        )
        .unwrap();
    let current = editor.current();
    assert_eq!(current.shape("title"), Some(Shape::Formula((3., 1.))));
    assert!(current
        .document()
        .source
        .starts_with(r#"title=text(axis,"edge (#1, #2)"#));
    assert_eq!(current.document().objects["title"].offset, Some((0., 42.)));
    let reopened = Scene::open(current.document().clone()).unwrap();
    assert_eq!(
        DisplayList::build(&reopened, None).unwrap().svg(),
        moved.svg()
    );
    editor.undo().unwrap();
    assert_eq!(*editor.current().document(), original);
    editor.redo().unwrap();
    assert_eq!(*editor.current().document(), *reopened.document());
}

#[test]
fn wide_annotation_fits_between_the_diameter_and_the_arc() {
    let source = r#"A=(-2,0)
B=(2,0)
O=midpoint(A,B)
X=midpoint(O,B)
s=segment(A,B)
c=circle(O,X)
T=text(O,"$xxxxxxxxxxxxxxxx$")"#;
    let mut editor = Editor::default();
    let list = editor.edit(vec![apply(source)], false, build).unwrap();
    let id = editor.current().document().objects["T"].id;
    let [l, t, r, b] = list
        .nodes
        .values()
        .find(|g| g.id == id)
        .unwrap()
        .paint_bounds();
    let (cx, cy) = list.frame.project((0., 0.));
    let radius = list.frame.scale;
    assert!(b < cy || t > cy);
    for x in [l, r] {
        for y in [t, b] {
            assert!((x - cx).hypot(y - cy) < radius);
        }
    }
}

#[test]
fn changing_text_style_rebuilds_the_label_without_changing_identity() {
    let mut editor = Editor::default();
    let source = "A=(0,0)\nlabel=text(A,\"$x$\\n$yyyy$\",auto,left,0)";
    let before = editor.edit(vec![apply(source)], false, build).unwrap();
    let id = editor.current().document().objects["label"].id;
    let change = apply(&source.replace("left,0", "right,90"));
    let after = editor
        .edit(vec![change], false, |draft, _| {
            DisplayList::build(draft, Some(&before))
        })
        .unwrap();
    assert_eq!(editor.current().document().objects["label"].id, id);
    assert_ne!(before.svg(), after.svg());
    assert_eq!(
        after.svg(),
        DisplayList::build(editor.current(), None).unwrap().svg()
    );
}

#[test]
fn invalid_text_annotations_locate_the_error_without_committing() {
    let mut editor = Editor::default();
    for suffix in [
        r#"text(A," \n ")"#,
        r#"text(A,"\\q $x")"#,
        r#"text(A,"a $\\frac{1}{2$")"#,
        r#"text(A,"x\tz")"#,
        r#"text(A,"x",0)"#,
        r#"text(A,"x",auto,middle)"#,
        r#"text(A,"x",auto,left,NaN)"#,
        r#"text(A,"x",auto,left,90,-2)"#,
        r#"text(A,"x",auto,left,90,24,0)"#,
        r#"text(A,"x",auto,left,90,24,1,42)"#,
        r#"text(c,"x")"#,
        r#"text(A,"$\\sum_{i=1}^{3}i$",1)"#,
    ] {
        let input = format!("A=(0,0)\nc=circle(A,A)\nnote={suffix}");
        let err = editor
            .edit(vec![apply(&input)], false, |draft, _| {
                DisplayList::build(draft, None).map(|_| ())
            })
            .unwrap_err();
        assert!(err.contains("Line 3:"), "{err}");
    }
    assert!(!editor.can_undo());
}
