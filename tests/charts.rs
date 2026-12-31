use graphtype::{DisplayList, Edit, Editor, Format, Scene};
use serde_json::json;

const SAMPLE: &str = include_str!("../examples/axes.txt");

fn apply(source: &str) -> Edit {
    Edit::Apply {
        source: source.into(),
    }
}

fn page(scene: &Scene, _: &Scene) -> Result<DisplayList, String> {
    DisplayList::build(scene, None)
}

#[test]
fn axes_share_ticks_across_views_and_follow_endpoint_edits() {
    let mut editor = Editor::default();
    let initial = editor.edit(vec![apply(SAMPLE)], false, page).unwrap();
    let ticks = |drawing: &DisplayList| {
        drawing
            .nodes
            .values()
            .filter(|p| p.name() == "time" && p.layer == 3)
            .count()
    };
    let editable = initial.export(Format::Text).unwrap();
    assert!(editable.contains("Time ") && editable.contains("Velocity "));
    let tikz = initial.export(Format::Tikz).unwrap();
    assert!(tikz.contains("rotate=90,") && tikz.contains(r"\displaystyle 12"));
    let measured = initial
        .nodes
        .values()
        .filter(|p| p.kind == "axis" || p.kind == "legend");
    for graphic in measured {
        let [l, t, r, b] = graphic.paint_bounds();
        assert!(
            l >= 0. && t >= 0. && r <= 900. && b <= 640.,
            "{:?}",
            graphic.paint_bounds()
        );
        assert_eq!(graphic.layer == 3, graphic.label().is_some());
    }
    let reduced = editor
        .edit(
            vec![Edit::Move {
                name: "X".into(),
                x: 4.,
                y: 0.,
            }],
            false,
            |draft, _| DisplayList::build(draft, Some(&initial)),
        )
        .unwrap();
    assert!(ticks(&initial) > ticks(&reduced));
    assert_eq!(
        reduced.svg(),
        DisplayList::build(editor.current(), None).unwrap().svg()
    );
    assert!(reduced
        .nodes
        .iter()
        .filter(|(_, p)| p.name() == "speed")
        .all(|(k, p)| p.unchanged(&initial.nodes[k])));
    editor.undo().unwrap();
    assert_eq!(
        initial.svg(),
        DisplayList::build(editor.current(), None).unwrap().svg()
    );
}

#[test]
fn legend_tracks_renames_and_style_without_rewriting_its_caption() {
    let script = r#"key=legend(P, s,"s, #1 $x$",  edge , "edge (2)\n$y$")
P=(0,0)
Q=(4,4)
s=segment(P,Q)
edge=arrow(Q,P)"#;
    let mut editor = Editor::default();
    let before = editor.edit(vec![apply(script)], false, page).unwrap();
    let style = serde_json::from_value(
        json!({"op":"style","name":"fit","color":"#009688","width":4,"dash":"dashed"}),
    )
    .unwrap();
    let after = editor
        .edit(
            vec![
                Edit::Rename {
                    name: "edge".into(),
                    to: "fit".into(),
                },
                style,
                Edit::Label {
                    name: "key".into(),
                    offset: Some((85., -70.)),
                },
            ],
            false,
            |draft, _| DisplayList::build(draft, Some(&before)),
        )
        .unwrap();
    let scene = editor.current();
    assert_eq!(
        scene.document().source,
        script
            .replace(" edge ,", " fit ,")
            .replace("edge=arrow", "fit=arrow")
    );
    assert_eq!(scene.dependents("fit").unwrap(), ["key"]);
    let mut swatches = 0;
    for part in after.nodes.values().filter(|p| p.name() == "key") {
        if let Some((_, anchor)) = part.label() {
            let [l, t, r, b] = part.paint_bounds();
            assert!((l.midpoint(r) - anchor.0 - 85.).abs() < 1e-9);
            assert!((t.midpoint(b) - anchor.1 + 70.).abs() < 1e-9);
        } else {
            let ink = serde_json::to_value(part.body()).unwrap();
            if ink["stroke"] == "#009688" {
                assert_eq!(ink["width"], 4.);
                assert_eq!(part.dash_pattern(), Some(vec![16., 8.]));
                swatches += 1;
            }
        }
    }
    assert_eq!(swatches, 1);
    let reopened = Scene::open(scene.document().clone()).unwrap();
    assert_eq!(
        after.svg(),
        DisplayList::build(&reopened, None).unwrap().svg()
    );
}

#[test]
fn wide_endpoint_labels_stay_in_view_and_keep_distinct_values() {
    let mut editor = Editor::default();
    let source = r#"O=(0,0)
A=(10,0)
B=(0,6)
t=axis(O,A,10000000000000000,10000000000000002,"Time")
v=axis(O,B,0.00001,0.000017,"Velocity")"#;
    let page = editor.edit(vec![apply(source)], false, page).unwrap();
    let tex = page.export(Format::Tikz).unwrap();
    assert!(tex.contains(r"1.0000000000000000\times 10^{16}"));
    assert!(tex.contains(r"1.0000000000000002\times 10^{16}"));
    for part in page.nodes.values().filter(|p| p.kind == "axis") {
        let [l, t, r, b] = part.paint_bounds();
        assert!(
            l >= 0. && t >= 0. && r <= 900. && b <= 640.,
            "{:?}",
            part.paint_bounds()
        );
    }
}

#[test]
fn invalid_chart_declarations_leave_the_last_good_drawing_intact() {
    let mut editor = Editor::default();
    editor.edit(vec![apply(SAMPLE)], false, page).unwrap();
    let revision = editor.revision();
    for bad in [
        r#"axis(O,X,1,1,"equal")"#,
        r#"axis(O,X,-1e308,1e308,"overflow")"#,
        r#"axis(O,X,NaN,1,"nan")"#,
        r#"axis(O,X,0,1,"open $x")"#,
        r#"axis(O,constant,0,1,"invalid endpoint")"#,
        r#"legend(O,constant)"#,
        r#"legend(O,  ,"empty")"#,
        r#"legend(X,rising,"ok",constant)"#,
        r#"legend(O,unknown,"missing")"#,
        r#"legend(constant,X,"anchor")"#,
    ] {
        let input = format!("{SAMPLE}\nbad={bad}");
        let error = editor
            .edit(vec![apply(&input)], false, page)
            .err()
            .expect("invalid declaration");
        assert!(error.contains("Line "), "{bad}: {error}");
        assert_eq!(editor.revision(), revision);
        assert_eq!(editor.current().document().source, SAMPLE);
    }
}
