use graphtype::{DisplayList, Edit, Editor, Format, Scene, Shape};
use serde_json::{json, Value};

fn apply(editor: &mut Editor, edit: Edit) {
    editor
        .edit(vec![edit], false, |draft, _| {
            DisplayList::build_workspace(draft, None).map(|_| ())
        })
        .unwrap();
}
fn drawing(source: &str) -> Editor {
    let mut editor = Editor::default();
    apply(
        &mut editor,
        Edit::Apply {
            source: source.into(),
        },
    );
    editor
}
fn paths(list: &DisplayList, name: &str) -> Vec<Vec<(f64, f64)>> {
    let node = list
        .nodes
        .values()
        .find(|n| n.name() == name && n.layer == 1)
        .unwrap();
    serde_json::from_value(json!(node.body())["strokes"].clone()).unwrap()
}
fn plot_x(scene: &Scene, list: &DisplayList, x: f64) -> f64 {
    let Some(Shape::Coordinates(cs)) = scene.shape("cs") else {
        panic!("missing coordinate frame")
    };
    list.frame.project(cs.map((x, 0.))).0
}

#[test]
fn coordinate_ticks_and_mathematical_curves_share_all_publication_paths() {
    let editor=drawing("O=(0,0)\ncs=coords(O,-6,6,-4,4,2,1)\na=scalar(1.5)\nf=plot(cs,a*sin(x),-6,6)\np=plot(cs,1/(x-0.123456789),-6,6)\nt=plot(cs,tan(x),-6,6)\nr=plot(cs,sqrt(x),-6,6)\nj=plot(cs,if(x<0,-1,1),-6,6)\nm=plot(cs,if(x<0,-x/2,sqrt(x)),-6,6)");
    let scene = editor.current();
    let list = DisplayList::build_workspace(scene, None).unwrap();
    assert!(
        list.publication_error.is_none(),
        "{:?}",
        list.publication_error
    );
    assert!(list
        .nodes
        .values()
        .any(|n| n.name() == "cs" && n.layer == 3));
    assert!(
        list.nodes
            .values()
            .filter(|n| n.name() == "cs" && n.layer == 1)
            .count()
            >= 2
    );
    assert!(!paths(&list, "f").is_empty());
    for (name, poles) in [
        ("p", vec![0.123456789]),
        (
            "t",
            vec![
                -1.5 * std::f64::consts::PI,
                -0.5 * std::f64::consts::PI,
                0.5 * std::f64::consts::PI,
                1.5 * std::f64::consts::PI,
            ],
        ),
        ("j", vec![0.]),
    ] {
        let strokes = paths(&list, name);
        assert!(strokes.len() >= 2, "{name}");
        for pole in poles {
            let x = plot_x(scene, &list, pole);
            assert!(
                strokes
                    .iter()
                    .all(|s| s.iter().all(|p| p.0 < x) || s.iter().all(|p| p.0 >= x)),
                "bridged {name} at {pole}"
            );
        }
    }
    let zero = plot_x(scene, &list, 0.);
    assert!(paths(&list, "r").iter().flatten().all(|p| p.0 >= zero));
    assert!(paths(&list, "m").iter().flatten().count() > 10);
    assert!(
        !list
            .plot_diagnostics
            .iter()
            .any(|(_, _, code)| *code == "plot_budget" || *code == "plot_undefined"),
        "{:?}",
        list.plot_diagnostics
    );
    let bounds = list.automatic_region();
    for format in [Format::Svg, Format::Text, Format::Embedded] {
        let svg = list.export_region(format, bounds, Some(640.)).unwrap();
        assert!(svg.contains("<polyline"));
    }
    assert!(list
        .export_region(Format::Tikz, bounds, Some(640.))
        .unwrap()
        .contains("\\draw["));
    assert!(list
        .pdf_region(bounds, Some(640.))
        .unwrap()
        .starts_with(b"%PDF-"));
    let emf = list.emf_region(bounds, Some(640.)).unwrap();
    assert_eq!(&emf[40..44], b" EMF");
}

#[test]
fn missing_numeric_inputs_and_empty_domains_are_distinguishable() {
    let editor =
        drawing("O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\na=scalar(sqrt(-1))\nf=plot(cs,a*x,-2,2)");
    let list = DisplayList::build_workspace(editor.current(), None).unwrap();
    assert!(list.publication_error.is_some());
    assert!(list
        .plot_diagnostics
        .iter()
        .any(|(_, _, code)| *code == "plot_undefined"));
    assert!(list.export(Format::Svg).is_err());
    let editor =
        drawing("O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\nf=plot(cs,x,3,4)\ng=plot(cs,10,-2,2)");
    let list = DisplayList::build_workspace(editor.current(), None).unwrap();
    assert!(list.publication_error.is_none());
    assert!(list
        .plot_diagnostics
        .iter()
        .any(|(_, _, code)| *code == "plot_outside_domain"));
    assert!(list
        .plot_diagnostics
        .iter()
        .any(|(_, _, code)| *code == "plot_empty"));
}

#[test]
fn unchanged_plot_ink_is_reused_on_unrelated_geometry_edit() {
    let mut editor =
        drawing("O=(0,0)\nA=(1,1)\ncs=coords(O,-2,2,-2,2,1,1)\na=scalar(1)\nf=plot(cs,a*x,-2,2)");
    let before = DisplayList::build_workspace(editor.current(), None).unwrap();
    apply(
        &mut editor,
        Edit::Move {
            name: "A".into(),
            x: 1.1,
            y: 1.2,
        },
    );
    let after = DisplayList::build_workspace(editor.current(), Some(&before)).unwrap();
    let plot = |list: &DisplayList| {
        list.nodes
            .iter()
            .find(|(_, n)| n.name() == "f" && n.layer == 1)
            .map(|(k, _)| *k)
            .unwrap()
    };
    let key = plot(&before);
    assert!(before.nodes[&key].same_ink(&after.nodes[&key]));
    let source = editor
        .current()
        .document()
        .source
        .replace("a=scalar(1)", "a=scalar(2)");
    apply(&mut editor, Edit::Apply { source });
    let changed = DisplayList::build_workspace(editor.current(), Some(&after)).unwrap();
    assert!(!changed.nodes[&key].same_ink(&after.nodes[&key]));
    let _: Value = json!(changed.nodes[&key].body());
}

#[test]
fn excessive_oscillation_cannot_publish_an_incomplete_flat_surrogate() {
    let editor = drawing("O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\nf=plot(cs,sin(1000000000*x),-2,2)");
    let list = DisplayList::build_workspace(editor.current(), None).unwrap();
    assert!(
        list.plot_diagnostics
            .iter()
            .any(|(_, _, c)| *c == "plot_budget"),
        "{:?}",
        list.plot_diagnostics
    );
    assert!(list.publication_error.is_some());
    assert!(list.pdf_region(list.automatic_region(), None).is_err());
}

#[test]
fn enlarged_publication_refines_only_curves_and_preserves_layout() {
    let editor=drawing("O=(0,0)\ncs=coords(O,-6,6,-4,4,1,1)\nf=plot(cs,sin(x),-6,6)\np=plot(cs,1/x,-6,6)\nt=plot(cs,tan(x),-6,6)\nr=plot(cs,sqrt(x),-6,6)\nm=plot(cs,if(x<0,-x/2,sqrt(x)),-6,6)");
    let scene = editor.current();
    let canonical = DisplayList::build_workspace(scene, None).unwrap();
    assert!(
        canonical.publication_error.is_none(),
        "{:?}",
        canonical.publication_error
    );
    let enlarged = canonical.publication_quality(scene, 4.).unwrap();
    assert!(
        enlarged.publication_error.is_none(),
        "{:?}",
        enlarged.publication_error
    );
    let vertices = |list: &DisplayList| paths(list, "f").iter().map(Vec::len).sum::<usize>();
    assert!(vertices(&enlarged) > vertices(&canonical));
    for (key, node) in &canonical.nodes {
        if ["f", "p", "t", "r", "m"].contains(&node.name()) {
            continue;
        }
        assert!(
            node.unchanged(&enlarged.nodes[key]),
            "Non-plot placement changed: {}",
            node.name()
        );
    }
    let zero = plot_x(scene, &enlarged, 0.);
    assert!(paths(&enlarged, "p")
        .iter()
        .all(|p| p.iter().all(|v| v.0 < zero) || p.iter().all(|v| v.0 > zero)));
    assert!(enlarged
        .pdf_region(canonical.automatic_region(), None)
        .is_ok());
    assert!(canonical.publication_quality(scene, 0.).is_err());
    // A quality-only list must not contaminate future interactive cache.
    let cold = DisplayList::build_workspace(scene, None).unwrap();
    let warm = DisplayList::build_workspace(scene, Some(&enlarged)).unwrap();
    assert_eq!(cold.svg(), warm.svg());
}

#[test]
fn coordinate_fit_rejects_unrepresentable_scale_transactionally() {
    // These coordinate windows individually satisfy their mathematical mapping
    // contract, but these aggregate extents cannot yield a valid legacy frame.
    for source in [
        "O=(0,0)\ncs=coords(O,0,1e-312,0,1e-312,1,1)",
        "O=(0,0)\na=coords(O,-1e308,-5e307,-1,1,1,1)\nb=coords(O,5e307,1e308,-1,1,1,1)",
    ] {
        let mut editor = Editor::default();
        assert!(
            editor
                .edit(
                    vec![Edit::Apply {
                        source: source.into()
                    }],
                    false,
                    |draft, _| DisplayList::build_workspace(draft, None).map(|_| ()),
                )
                .is_err(),
            "{source}"
        );
        assert!(!editor.can_undo());
    }
}

#[test]
fn parametric_and_polar_publish_shared_vector_paths_and_refine_without_relayout() {
    let editor = drawing("O=(0,0)\nA=(1,1)\ncs=coords(O,-4,4,-4,4,1,1)\na=scalar(2)\ne=parametric(cs,a*cos(t),sin(t),0,6.283185307179586)\nr=polar(cs,1.5*cos(3*theta),0,6.283185307179586)\nl=parametric(cs,sin(2*t),sin(3*t),0,6.283185307179586)\nE=curvelabel(A,e)\nR=curvelabel(A,r)");
    let scene = editor.current();
    let list = DisplayList::build_workspace(scene, None).unwrap();
    assert!(
        list.publication_error.is_none(),
        "{:?}",
        list.publication_error
    );
    for name in ["e", "r", "l"] {
        assert!(paths(&list, name).iter().flatten().count() > 100, "{name}");
    }
    let larger = list.publication_quality(scene, 4.).unwrap();
    assert!(
        larger.publication_error.is_none(),
        "{:?}",
        larger.publication_error
    );
    assert!(
        paths(&larger, "e").iter().flatten().count() > paths(&list, "e").iter().flatten().count()
    );
    for name in ["E", "R"] {
        let (key, label) = list.nodes.iter().find(|(_, n)| n.name() == name).unwrap();
        assert_eq!(label.kind, "curvelabel");
        assert_eq!(label.layer, 3);
        assert!(label.unchanged(&larger.nodes[key]));
    }
    let bounds = list.automatic_region();
    for format in [Format::Svg, Format::Text, Format::Embedded] {
        assert!(larger
            .export_region(format, bounds, Some(2400.))
            .unwrap()
            .contains("<polyline"));
    }
    assert!(larger
        .export_region(Format::Tikz, bounds, Some(2400.))
        .unwrap()
        .contains("\\draw["));
    assert!(larger
        .pdf_region(bounds, Some(2400.))
        .unwrap()
        .starts_with(b"%PDF-"));
    assert_eq!(
        &larger.emf_region(bounds, Some(2400.)).unwrap()[40..44],
        b" EMF"
    );
}

#[test]
fn linked_curve_label_retypesets_on_rename_and_expression_edit_but_not_anchor_move() {
    let mut editor = drawing("O=(0,0)\nA=(1,1)\ncs=coords(O,-4,4,-4,4,1,1)\nf=parametric(cs,cos(t),sin(t),0,6.283185307179586)\nL=curvelabel(A,f)");
    let before = DisplayList::build_workspace(editor.current(), None).unwrap();
    let key =
        |list: &DisplayList, name| *list.nodes.iter().find(|(_, n)| n.name() == name).unwrap().0;
    let label_key = key(&before, "L");
    let curve_key = key(&before, "f");
    apply(
        &mut editor,
        Edit::Move {
            name: "A".into(),
            x: 1.5,
            y: 1.5,
        },
    );
    let moved = DisplayList::build_workspace(editor.current(), Some(&before)).unwrap();
    assert!(before.nodes[&label_key].same_ink(&moved.nodes[&label_key]));
    assert!(before.nodes[&curve_key].same_ink(&moved.nodes[&curve_key]));
    assert_ne!(
        before.nodes[&label_key].offset,
        moved.nodes[&label_key].offset
    );
    apply(
        &mut editor,
        Edit::Rename {
            name: "f".into(),
            to: "curve_1".into(),
        },
    );
    let renamed = DisplayList::build_workspace(editor.current(), Some(&moved)).unwrap();
    assert!(!renamed.nodes[&label_key].same_ink(&moved.nodes[&label_key]));
    assert!(editor
        .current()
        .document()
        .source
        .contains("curvelabel(A,curve_1)"));
    let source = editor
        .current()
        .document()
        .source
        .replace("cos(t),sin(t)", "2*cos(t),sin(t)");
    apply(&mut editor, Edit::Apply { source });
    let edited = DisplayList::build_workspace(editor.current(), Some(&renamed)).unwrap();
    assert!(!edited.nodes[&label_key].same_ink(&renamed.nodes[&label_key]));
    let doc = serde_json::from_value(json!(editor.current().document())).unwrap();
    let reopened = Scene::open(doc).unwrap();
    assert_eq!(
        edited.svg(),
        DisplayList::build_workspace(&reopened, None).unwrap().svg()
    );
}

#[test]
fn two_dimensional_poles_and_exhaustion_have_explicit_publication_status() {
    let editor=drawing("O=(0,0)\ncs=coords(O,-3,3,-3,3,1,1)\nf=parametric(cs,1/(t-0.123456789),t,-2,2)\ng=polar(cs,1/(theta-0.123456789),-1,1)");
    let list = DisplayList::build_workspace(editor.current(), None).unwrap();
    assert!(
        list.publication_error.is_none(),
        "{:?}",
        list.publication_error
    );
    let center = plot_x(editor.current(), &list, 0.);
    for name in ["f", "g"] {
        let strokes = paths(&list, name);
        assert!(strokes.len() >= 2, "{name}");
        assert!(
            strokes
                .iter()
                .all(|s| s.iter().all(|p| p.0 < center) || s.iter().all(|p| p.0 > center)),
            "{name}"
        );
    }
    let editor=drawing("O=(0,0)\ncs=coords(O,-3,3,-3,3,1,1)\nf=parametric(cs,sin(1e9*t),cos(1e9*t),0,6.283185307179586)");
    let list = DisplayList::build_workspace(editor.current(), None).unwrap();
    assert!(list
        .plot_diagnostics
        .iter()
        .any(|(_, _, code)| *code == "plot_budget"));
    assert!(list.export(Format::Svg).is_err());
}
