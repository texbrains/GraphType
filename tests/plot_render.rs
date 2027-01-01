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
