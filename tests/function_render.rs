//! Numeric function definitions are source data; the shared retained plot
//! renderer evaluates immutable closures under the existing publication caps.
use graphtype::{DisplayList, Edit, Editor, Format, Scene};
use serde_json::json;

fn commit(editor: &mut Editor, edit: Edit, previous: Option<&DisplayList>) -> DisplayList {
    editor
        .edit(vec![edit], false, |scene, _| {
            DisplayList::build_workspace(scene, previous)
        })
        .unwrap()
}
fn drawing(source: &str) -> (Editor, DisplayList) {
    let mut editor = Editor::default();
    let list = commit(
        &mut editor,
        Edit::Apply {
            source: source.into(),
        },
        None,
    );
    (editor, list)
}
fn mark(list: &DisplayList, name: &str) -> u64 {
    *list
        .nodes
        .iter()
        .find(|(_, g)| g.name() == name && g.layer == 1)
        .unwrap()
        .0
}
fn paths(list: &DisplayList, name: &str) -> Vec<Vec<(f64, f64)>> {
    serde_json::from_value(json!(list.nodes[&mark(list, name)].body())["strokes"].clone()).unwrap()
}
fn exports(list: &DisplayList) -> Vec<Vec<u8>> {
    let mut out = [Format::Svg, Format::Text, Format::Embedded, Format::Tikz]
        .into_iter()
        .map(|format| list.export(format).unwrap().into_bytes())
        .collect::<Vec<_>>();
    out.push(list.pdf().unwrap());
    out.push(list.emf().unwrap());
    out
}

#[test]
fn named_function_capture_move_body_edit_and_reopen_invalidate_only_affected_plot_ink() {
    let source="A=(0,0)\nB=(2,0)\nC=(1,1)\ns=segment(A,B)\na=length(s)\nu=function(x,a*sin(x))\ncs=coords(A,-4,4,-6,6,1,1)\nf=plot(cs,u(x),-4,4)\ng=plot(cs,cos(x),-4,4)\nL=curvelabel(C,f)";
    let (mut editor, old) = drawing(source);
    assert!(
        old.publication_error.is_none(),
        "{:?}",
        old.publication_error
    );
    assert!(!old.nodes.values().any(|n| n.name() == "u"));
    let f = mark(&old, "f");
    let g = mark(&old, "g");
    let unrelated = commit(
        &mut editor,
        Edit::Move {
            name: "C".into(),
            x: 1.2,
            y: 1.3,
        },
        Some(&old),
    );
    assert!(old.nodes[&f].same_ink(&unrelated.nodes[&f]));
    let moved = commit(
        &mut editor,
        Edit::Move {
            name: "B".into(),
            x: 3.,
            y: 0.,
        },
        Some(&unrelated),
    );
    assert!(!unrelated.nodes[&f].same_ink(&moved.nodes[&f]));
    assert!(unrelated.nodes[&g].same_ink(&moved.nodes[&g]));
    assert_ne!(paths(&old, "f"), paths(&moved, "f"));
    let source = editor
        .current()
        .document()
        .source
        .replace("a*sin(x)", "a*cos(x)");
    let edited = commit(&mut editor, Edit::Apply { source }, Some(&moved));
    assert!(!moved.nodes[&f].same_ink(&edited.nodes[&f]));
    assert!(moved.nodes[&g].same_ink(&edited.nodes[&g]));
    let reopened =
        Scene::open(serde_json::from_value(json!(editor.current().document())).unwrap()).unwrap();
    let cold = DisplayList::build_workspace(&reopened, None).unwrap();
    assert_eq!(exports(&edited), exports(&cold));
    let larger = edited.publication_quality(editor.current(), 2.).unwrap();
    assert!(
        larger.publication_error.is_none(),
        "{:?}",
        larger.publication_error
    );
    assert!(
        paths(&larger, "f").iter().flatten().count() > paths(&edited, "f").iter().flatten().count()
    );
    let (label_key, label) = edited.nodes.iter().find(|(_, n)| n.name() == "L").unwrap();
    assert!(label.unchanged(&larger.nodes[label_key]));
}

#[test]
fn named_calls_render_parametric_and_polar_and_share_all_publication_writers() {
    let (editor,list)=drawing("O=(0,0)\nu=function(x,cos(x))\nv=function(x,sin(x))\ncs=coords(O,-3,3,-3,3,1,1)\ne=parametric(cs,2*u(t),v(t),0,6.283185307179586)\nr=polar(cs,1.5*u(3*theta),0,6.283185307179586)");
    assert!(
        list.publication_error.is_none(),
        "{:?}",
        list.publication_error
    );
    for name in ["e", "r"] {
        assert!(paths(&list, name).iter().flatten().count() > 100);
    }
    let larger = list.publication_quality(editor.current(), 2.).unwrap();
    assert!(
        larger.publication_error.is_none(),
        "{:?}",
        larger.publication_error
    );
    assert!(
        paths(&larger, "r").iter().flatten().count() > paths(&list, "r").iter().flatten().count()
    );
    assert_eq!(exports(&larger).len(), 6);
}

#[test]
fn named_call_interval_guard_splits_poles_and_budget_failures_are_not_domain_gaps() {
    let (editor,list)=drawing("O=(0,0)\ncs=coords(O,-4,4,-6,6,1,1)\nu=function(x,1/(x-0.5))\nf=plot(cs,u(x),-4,4)\ng=plot(cs,u(u(x)),-4,4)");
    assert!(
        list.publication_error.is_none(),
        "{:?}",
        list.publication_error
    );
    let frame = editor.current().frame();
    for (name, poles) in [("f", vec![0.5]), ("g", vec![0.5, 2.5])] {
        let paths = paths(&list, name);
        assert!(paths.len() >= 2, "{name}");
        for pole in poles {
            let x = frame.project((pole, 0.)).0;
            // The mathematical sample adjacent to a pole may round to the
            // same page x. Require distinct strokes with no straddling.
            assert!(paths.iter().any(|s| s.iter().any(|p| p.0 < x)));
            assert!(paths.iter().any(|s| s.iter().any(|p| p.0 > x)));
            assert!(
                paths
                    .iter()
                    .all(|s| s.iter().all(|p| p.0 <= x) || s.iter().all(|p| p.0 >= x)),
                "{name} bridged {pole}"
            );
        }
    }
    // Oversized expansion is a source error, not an undefined mathematical
    // domain. Keep the prior committed document intact.
    let body = std::iter::repeat_n("x", 40).collect::<Vec<_>>().join("+");
    let calls = std::iter::repeat_n("u(x)", 30)
        .collect::<Vec<_>>()
        .join("+");
    let source = format!(
        "O=(0,0)\ncs=coords(O,-2,2,-3000,3000,1,1)\nu=function(x,{body})\nf=plot(cs,{calls},-2,2)"
    );
    let (mut rejected, _) = drawing("O=(0,0)");
    let original = rejected.current().document().clone();
    assert!(rejected
        .edit(vec![Edit::Apply { source }], false, |scene, _| {
            DisplayList::build_workspace(scene, None)
        })
        .is_err());
    assert_eq!(rejected.current().document(), &original);
    // Below the per-expression cap, repeated callable work still consumes
    // the shared adaptive-sampling budget. The mathematical curve itself is
    // just y=x, so exhaustion cannot be blamed on a difficult domain.
    let body = std::iter::repeat_n("x/40", 40)
        .collect::<Vec<_>>()
        .join("+");
    let calls = std::iter::repeat_n("u(x)/12", 12)
        .collect::<Vec<_>>()
        .join("+");
    let source = format!(
        "O=(0,0)\ncs=coords(O,-4,4,-4,4,1,0.5)\nu=function(x,{body})\nf=plot(cs,{calls},-4,4)"
    );
    let (_, budget) = drawing(&source);
    assert!(budget
        .plot_diagnostics
        .iter()
        .any(|(_, _, code)| *code == "plot_budget"));
    assert!(!budget
        .plot_diagnostics
        .iter()
        .any(|(_, _, code)| *code == "plot_undefined"));
    assert!(budget.export(Format::Svg).is_err());
    let (_, alias) = drawing(
        "O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\nu=function(x,sin(1e9*x))\nf=plot(cs,u(x),-2,2)",
    );
    assert!(alias
        .plot_diagnostics
        .iter()
        .any(|(_, _, code)| *code == "plot_budget"));
    assert!(alias.export(Format::Svg).is_err());
}

#[test]
fn unused_function_definitions_have_no_ink_and_keep_legacy_publication_exact() {
    let source = "O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\nf=plot(cs,sin(x),-2,2)";
    let (_, old) = drawing(source);
    let (_, new) = drawing(&format!(
        "{source}\na=scalar(1/0)\nu=function(x,a*x)\nv=function(x,x^2)"
    ));
    assert!(new.publication_error.is_none());
    assert_eq!(exports(&old), exports(&new));
    assert!(!new
        .nodes
        .values()
        .any(|g| g.name() == "u" || g.name() == "v"));
    let (_, bad) = drawing(&format!(
        "{source}\na=scalar(1/0)\nu=function(x,a*x)\ng=plot(cs,u(x),-2,2)"
    ));
    assert!(bad.publication_error.is_some());
    assert!(bad
        .plot_diagnostics
        .iter()
        .any(|(_, _, code)| *code == "plot_undefined"));
}
