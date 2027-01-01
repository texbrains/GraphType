use graphtype::{DisplayList, Editor, Format, Scene};
use serde_json::{json, Value};

fn edit(
    editor: &mut Editor,
    previous: Option<&DisplayList>,
    edits: Value,
) -> Result<DisplayList, String> {
    let edits = serde_json::from_value(edits).map_err(|error| error.to_string())?;
    editor.edit(edits, false, |scene, _| DisplayList::build(scene, previous))
}

#[test]
fn measured_world_values_publish_as_text_with_independent_units_and_precision() {
    let source = "A=(0,0)
B=(4,0)
C=(0,-3)
M=midpoint(B,C)
edge=segment(B,C)
v=arrow(A,C)
c=circle(A,B)
inner=incircle(A,B,C)
outer=circumcircle(A,B,C)
arc=angle(A,B,C)
corner=rightangle(B,A,C)
tri=triangle(A,B,C)
distance=measure(edge)
length=measure(v)
radius=measure(c)
ri=measure(inner)
ro=measure(outer)
alpha=measure(arc)
beta=measure(corner)
area=measure(tri)
point=measure(C)
center=measure(M)";
    let page = edit(
        &mut Editor::default(),
        None,
        json!([
            {"op":"apply","source":source},
            {"op":"style","name":"distance","unit":"cm"},
            {"op":"style","name":"length","unit":"mm","precision":0},
            {"op":"style","name":"radius","unit":"ft"},
            {"op":"style","name":"ri","unit":"in"},
            {"op":"style","name":"ro","unit":"km","precision":9},
            {"op":"style","name":"alpha","unit":"rad","precision":3},
            {"op":"style","name":"area","unit":"cm"},
            {"op":"style","name":"point","unit":"m"}
        ]),
    )
    .unwrap();
    let svg = page.export(Format::Text).unwrap();
    for value in [
        "5.00 cm",
        "3 mm",
        "4.00 ft",
        "1.00 in",
        "2.500000000 km",
        "0.644 rad",
        "90.00°",
        "6.00 cm²",
        "(0.00, -3.00) m",
        "(2.00, -1.50)",
    ] {
        assert!(svg.contains(value), "missing {value}");
    }
    let tex = page.export(Format::Tikz).unwrap();
    assert!(tex.contains(r"5.00\ cm") && tex.contains(r"0.644\ rad"));
    assert!(page.export(Format::Embedded).unwrap().contains("6.00 cm²"));
    assert!(page.pdf().unwrap().starts_with(b"%PDF-"));
    assert_eq!(&page.emf().unwrap()[40..44], b" EMF");
}

#[test]
fn automatic_labels_use_the_angle_interior_and_the_visible_arc_of_a_large_circle() {
    let source = include_str!("../examples/measurements.txt");
    let page = edit(
        &mut Editor::default(),
        None,
        json!([{"op":"apply","source":source},{"op":"move","name":"C","x":1.25,"y":2.75}]),
    )
    .unwrap();
    let angle = page.nodes.values().find(|p| p.name() == "opening").unwrap();
    let [left, _, _, bottom] = angle.paint_bounds();
    let (x, y) = page.frame.project((0., 0.));
    assert!(bottom < y && left > x, "angle label must stay above AB");

    let source = "A=(0,0)\nB=(6,0)\nC=(2,0.1)\nc=circumcircle(A,B,C)\nr=measure(c)";
    let page = edit(
        &mut Editor::default(),
        None,
        json!([{"op":"apply","source":source}]),
    )
    .unwrap();
    let radius = page.nodes.values().find(|p| p.name() == "r").unwrap();
    let [l, t, r, b] = radius.paint_bounds();
    assert!(l >= 0. && t >= 0. && r <= 900. && b <= 640.);
    assert!(page.export(Format::Text).unwrap().contains("40.06"));
}

#[test]
fn incompatible_units_are_checked_on_rebind_and_reopen_even_for_undefined_geometry() {
    let source = "A=(0,0)\nB=(4,0)\nC=(2,0)\ns=segment(A,B)\na=angle(B,A,C)\nm=measure(s)";
    let mut editor = Editor::default();
    edit(
        &mut editor,
        None,
        json!([
            {"op":"apply","source":source},{"op":"style","name":"m","unit":"cm"}
        ]),
    )
    .unwrap();
    let rebound = source.replace("measure(s)", "measure(a)");
    let mut saved = editor.current().document().clone();
    saved.source.clone_from(&rebound);
    assert!(Scene::open(saved).is_err());
    let apply = json!({"op":"apply","source":rebound});
    assert!(edit(&mut editor, None, json!([apply])).is_err());
    assert_eq!(editor.current().document().source, source);
    let page = edit(
        &mut editor,
        None,
        json!([
            {"op":"resetstyle","name":"m"}, apply, {"op":"move","name":"C","x":0,"y":3}
        ]),
    )
    .unwrap();
    assert!(page.export(Format::Text).unwrap().contains("90.00°"));
}

#[test]
fn changing_length_at_a_fixed_midpoint_refreshes_the_label_and_preserves_edits() {
    let source = "size=measure(edge) # edge\nedge=segment(A,B)\nA=(-2,0)\nB=(2,0)";
    let mut editor = Editor::default();
    let before = edit(
        &mut editor,
        None,
        json!([
            {"op":"apply","source":source},
            {"op":"label","name":"size","offset":[17,-35]},
            {"op":"style","name":"size","color":"#227799","precision":1,"unit":"m"}
        ]),
    )
    .unwrap();
    assert!(before.export(Format::Text).unwrap().contains("4.0 m"));
    let id = editor.current().document().objects["size"].id;
    let after = edit(
        &mut editor,
        Some(&before),
        json!([
            {"op":"rename","name":"edge","to":"base"},
            {"op":"move","name":"A","x":-3,"y":0},
            {"op":"move","name":"B","x":3,"y":0}
        ]),
    )
    .unwrap();
    let anchor = |page: &DisplayList| {
        let label = page.nodes.values().find(|n| n.id == id).unwrap();
        let (_, anchor) = label.label().unwrap();
        let [left, top, right, bottom] = label.paint_bounds();
        assert!((left.midpoint(right) - anchor.0 - 17.).abs() < 1e-9);
        assert!((top.midpoint(bottom) - anchor.1 + 35.).abs() < 1e-9);
        anchor
    };
    assert_eq!(anchor(&before), anchor(&after));
    assert!(after.export(Format::Text).unwrap().contains("6.0 m"));
    assert_eq!(editor.current().dependents("base").unwrap(), ["size"]);
    let saved = json!(editor.current().document());
    assert!(saved["source"]
        .as_str()
        .unwrap()
        .starts_with("size=measure(base) # edge"));
    assert_eq!(
        saved["objects"]["size"],
        json!({"id":id,"color":"#227799","precision":1,"unit":"m","offset":[17.,-35.]})
    );
    let reopened = Scene::open(serde_json::from_value(saved).unwrap()).unwrap();
    let full = DisplayList::build(&reopened, None).unwrap();
    assert_eq!(
        after.export(Format::Svg).unwrap(),
        full.export(Format::Svg).unwrap()
    );
}

#[test]
fn collinear_points_leave_area_zero_and_block_publication_of_an_undefined_radius() {
    let source = "A=(0,0)\nB=(4,0)\nC=(0,3)\ntri=triangle(A,B,C)\narea=measure(tri)\n\
                  inner=incircle(A,B,C)\nreadout=measure(inner)";
    let mut editor = Editor::default();
    let valid = edit(&mut editor, None, json!([{"op":"apply","source":source}])).unwrap();
    let flat = edit(
        &mut editor,
        Some(&valid),
        json!([{"op":"move","name":"C","x":2,"y":0}]),
    )
    .unwrap();
    let saved = serde_json::to_vec(editor.current().document()).unwrap();
    let reopened = Scene::open(serde_json::from_slice(&saved).unwrap()).unwrap();
    let page = DisplayList::build(&reopened, None).unwrap();
    let check = |error: String| {
        assert!(
            error.contains("readout") && error.contains("inner"),
            "{error}"
        );
    };
    for format in [Format::Svg, Format::Text, Format::Embedded, Format::Tikz] {
        check(page.export(format).unwrap_err());
    }
    check(page.pdf().unwrap_err());
    check(page.emf().unwrap_err());
    let hidden = edit(
        &mut editor,
        Some(&flat),
        json!([{"op":"visibility","name":"readout","visible":false}]),
    )
    .unwrap();
    assert!(hidden
        .export(Format::Text)
        .unwrap()
        .contains(">0.00</text>"));
    editor.undo().unwrap();
    editor.undo().unwrap();
    let restored = DisplayList::build(editor.current(), Some(&flat)).unwrap();
    assert_eq!(
        restored.export(Format::Text).unwrap(),
        valid.export(Format::Text).unwrap()
    );
}

#[test]
fn invalid_measurements_and_incompatible_styles_leave_the_last_good_drawing_intact() {
    let source =
        "A=(0,0)\nB=(4,0)\nC=(0,3)\ns=segment(A,B)\na=angle(B,A,C)\nm=measure(s)\nn=measure(a)";
    let mut editor = Editor::default();
    edit(
        &mut editor,
        None,
        json!([{"op":"apply","source":source},{"op":"style","name":"m","unit":"cm"}]),
    )
    .unwrap();
    let original = editor.current().document().clone();
    let revision = editor.revision();
    // Rebinding a length with a cm override to an angle must not produce a mislabeled value.
    let rebound = source.replace("measure(s)", "measure(a)");
    assert!(edit(&mut editor, None, json!([{"op":"apply","source":rebound}])).is_err());
    for bad in [
        "measure()",
        "measure(A,B)",
        "measure(unknown)",
        "measure(m)",
    ] {
        let input = format!("{source}\nbad={bad}");
        let error = edit(&mut editor, None, json!([{"op":"apply","source":input}]))
            .err()
            .expect("invalid measurement");
        assert!(error.contains("Line 8"), "{bad}: {error}");
    }
    for style in [
        json!({"op":"style","name":"m","precision":10}),
        json!({"op":"style","name":"m","precision":1.5}),
        json!({"op":"style","name":"s","precision":1}),
        json!({"op":"style","name":"m","unit":"rad"}),
        json!({"op":"style","name":"n","unit":"cm"}),
        json!({"op":"style","name":"n","unit":"none"}),
    ] {
        let batch = json!([{"op":"move","name":"B","x":7,"y":0},style]);
        assert!(edit(&mut editor, None, batch).is_err(), "{style}");
        assert_eq!(editor.current().document(), &original);
        assert_eq!(editor.revision(), revision);
    }
}
