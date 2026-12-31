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
fn boxed_native_text_reuses_outlines_by_weight_and_keeps_local_color() {
    let e = scene(
        r#"A=(0,0)
L=formula(A,"\\mbox{中\\textcolor{red}{\\textbf{中}}中}")"#,
    );
    let svg = render(e.current()).unwrap().svg;
    let uses: Vec<_> = svg
        .split("<use xlink:href=\"")
        .skip(1)
        .map(|s| s.split_once('"').unwrap())
        .collect();
    let [(regular, _), (bold, style), (again, _)] = uses.last_chunk::<3>().unwrap();
    assert_eq!(regular, again);
    assert_ne!(regular, bold);
    assert!(style.starts_with(" fill=\"#ff0000\""));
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
        Edit::Style(graphtype::StyleEdit {
            name: "Center".into(),
            color: Some("#ba3456".into()),
            ..Default::default()
        }),
        Edit::Apply {
            source: "B=(1,2)\nA=(0,0)".into(),
        },
        Edit::Fit,
    ] {
        list = update(&mut editor, &list, edit);
    }
}

fn label_center(list: &DisplayList, name: &str) -> (f64, f64) {
    let label = list
        .nodes
        .values()
        .find(|g| g.label().is_some_and(|(n, _)| n == name))
        .unwrap();
    let [a, b, c, d] = label.paint_bounds();
    ((a + c) / 2., (b + d) / 2.)
}

#[test]
fn small_endpoint_moves_keep_the_midpoint_label_on_the_same_side() {
    let mut editor = scene(include_str!("../examples/circles.txt"));
    let mut list = DisplayList::build(editor.current(), None).unwrap();
    list = update(&mut editor, &list, move_to("A", 0., 0.92));
    for y in [0.93, 0.92] {
        let old = label_center(&list, "M");
        list = update(&mut editor, &list, move_to("A", 0., y));
        let now = label_center(&list, "M");
        assert!((now.0 - old.0).hypot(now.1 - old.1) < 1.);
    }
}

#[test]
fn manual_labels_reserve_space_follow_anchors_and_survive_reopen() {
    let mut editor = scene("A=(0,0)\nB=(4,0)\nv=arrow(A,B)\nf=formula(v,\"F_1\")");
    let original = DisplayList::build(editor.current(), None).unwrap();
    let auto_a = label_center(&original, "A");
    let anchor = original.frame.project((2., 0.));
    let offset = (auto_a.0 - anchor.0, auto_a.1 - anchor.1);
    let manual = update(
        &mut editor,
        &original,
        Edit::Label {
            name: "f".into(),
            offset: Some(offset),
        },
    );
    assert_ne!(label_center(&manual, "A"), auto_a);
    let center = label_center(&manual, "f");
    assert!((center.0 - auto_a.0).abs() < 1e-8 && (center.1 - auto_a.1).abs() < 1e-8);
    let moved = update(&mut editor, &manual, move_to("B", 4., 1.));
    let center = label_center(&moved, "f");
    assert!((center.1 - auto_a.1 + moved.frame.scale / 2.).abs() < 1e-8);
    let reopened = Scene::open(editor.current().document().clone()).unwrap();
    assert_eq!(render(&reopened).unwrap().svg, moved.svg());
    let collapsed = update(&mut editor, &moved, move_to("B", 0., 0.));
    assert!(editor.current().shape("f").is_none());
    assert!(!collapsed.warnings.is_empty());
    let restored = update(&mut editor, &collapsed, move_to("B", 4., 1.));
    assert_eq!(restored.svg(), moved.svg());
    let auto = update(
        &mut editor,
        &restored,
        Edit::Label {
            name: "f".into(),
            offset: None,
        },
    );
    assert_ne!(label_center(&auto, "f"), center);
    let changed = update(
        &mut editor,
        &auto,
        Edit::Apply {
            source: "A=(0,0)\nB=(4,1)\nv=arrow(A,B)\nf=formula(v,\"F_2\")".into(),
        },
    );
    assert_ne!(changed.svg(), auto.svg());
}

#[test]
fn hidden_arrow_endpoints_leave_clean_tips_and_independent_formula_labels() {
    let mut editor = scene(include_str!("../examples/incline.txt"));
    let original = DisplayList::build(editor.current(), None).unwrap();
    let mut list = DisplayList::build(editor.current(), Some(&original)).unwrap();
    let hide = |name: &str| Edit::Visibility {
        name: name.into(),
        visible: false,
    };
    for (name, arrow) in [("P", "weight"), ("Q", "normal"), ("R", "friction")] {
        list = update(&mut editor, &list, hide(name));
        let items = &editor.current().document().objects;
        assert_eq!(list.frame, original.frame);
        assert!(!list.nodes.values().any(|node| node.id == items[name].id));
        let handle = &list.hidden_points.last().unwrap().point;
        assert_eq!(handle.name, name);
        let tip = |drawing: &DisplayList| {
            let node = drawing
                .nodes
                .values()
                .find(|n| n.id == items[arrow].id)
                .unwrap();
            let body = serde_json::to_value(node.body()).unwrap();
            (
                body["arrow"][2].as_f64().unwrap(),
                body["arrow"][3].as_f64().unwrap(),
            )
        };
        assert_eq!(tip(&list), (handle.px, handle.py));
        assert_ne!(tip(&original), tip(&list));
    }
    assert_eq!(list.svg().matches("<line ").count(), 3);
    list = update(&mut editor, &list, hide("weight"));
    assert_eq!(list.svg().matches("<line ").count(), 2);
    for formula in ["w", "n", "f"] {
        assert!(list
            .nodes
            .values()
            .any(|node| node.label().is_some_and(|(name, _)| name == formula)));
    }
    for _ in 0..4 {
        editor.undo().unwrap();
    }
    assert_eq!(render(editor.current()).unwrap().svg, original.svg());
}

#[test]
fn hidden_locked_annotations_keep_their_dependencies_across_all_exports() {
    use graphtype::Format;
    let mut editor = scene("A=(0,0)\ncaption=text(A,\"Time $t$\")");
    let hide = |name: &str| Edit::Visibility {
        name: name.into(),
        visible: false,
    };
    let initial = DisplayList::build(editor.current(), None).unwrap();
    let caption = update(&mut editor, &initial, hide("A"));
    assert_eq!(caption.nodes.len(), 1);
    let locked = update(
        &mut editor,
        &caption,
        Edit::Lock {
            name: "caption".into(),
            locked: true,
        },
    );
    let hidden = update(&mut editor, &locked, hide("caption"));
    let empty = DisplayList::build(&Scene::default(), None).unwrap();
    for format in [Format::Svg, Format::Text, Format::Embedded, Format::Tikz] {
        assert_eq!(
            hidden.export(format).unwrap(),
            empty.export(format).unwrap()
        );
    }
    assert_eq!(editor.current().dependents("A").unwrap(), ["caption"]);
    let delete = Edit::Delete {
        name: "A".into(),
        cascade: true,
    };
    let error = editor.edit(vec![delete], false, |_, _| Ok(())).unwrap_err();
    assert!(error.contains("caption"), "{error}");
    editor.undo().unwrap();
    assert_eq!(render(editor.current()).unwrap().svg, caption.svg());
}
