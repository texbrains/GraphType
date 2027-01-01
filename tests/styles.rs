use graphtype::{DisplayList, Edit, Editor, Format, Scene};
use serde_json::{json, Value};

const DRAWING: &str = r#"A=(0,0)
B=(4,0)
C=(0,3)
tri=triangle(A,B,C)
c=circle(A,C)
v=arrow(A,B)
l=line(A,B)
n=perpendicular(B,l)
angleMark=rightangle(C,A,B)
ticksOnV=ticks(v,3)
parallelOnV=parallelmark(v,2)
f=formula(A,"x^2")
t=text(C,"A $x$",auto,left,0,22)"#;

fn apply(editor: &mut Editor, request: Value) -> Result<(), String> {
    let edit = serde_json::from_value(request).map_err(|e| e.to_string())?;
    editor.edit(vec![edit], false, |draft, _| {
        DisplayList::build(draft, None).map(|_| ())
    })
}

fn drawing() -> Editor {
    let mut editor = Editor::default();
    apply(&mut editor, json!({"op":"apply","source":DRAWING})).unwrap();
    editor
}

fn list(editor: &Editor) -> DisplayList {
    DisplayList::build(editor.current(), None).unwrap()
}

fn body(page: &DisplayList, name: &str) -> Value {
    let mark = page
        .nodes
        .values()
        .find(|n| n.name() == name && n.layer != 3)
        .unwrap();
    json!(mark.body())
}

#[test]
fn strokes_markers_and_font_sizes_survive_relayout_save_and_both_exports() {
    let mut e = drawing();
    let before = list(&e);
    for change in [
        json!({"name":"c","width":4,"dash":"dashdot","fill":"#bada55","opacity":0.6}),
        json!({"name":"tri","fill":"#225588","dash":"dotted"}),
        json!({"name":"v","arrow":"both","dash":"dashed"}),
        json!({"name":"A","fontSize":40}),
        json!({"name":"t","fontSize":44}),
        json!({"name":"f","fontSize":48,"opacity":0.25}),
        json!({"name":"angleMark","color":"#ff6600","width":6}),
    ] {
        let mut op = change;
        op["op"] = "style".into();
        apply(&mut e, op).unwrap();
    }
    let page = DisplayList::build(e.current(), Some(&before)).unwrap();
    assert_eq!(page.svg(), list(&e).svg());
    let svg = page.svg();
    for token in [
        r##"fill="#bada55""##,
        r##"fill="#225588""##,
        r#"stroke-dasharray="16 8 4 8""#,
        r#"opacity="0.6""#,
        r#"opacity="0.25""#,
        r##"stroke="#ff6600""##,
    ] {
        assert!(svg.contains(token), "{token}");
    }
    let tex = page.export(Format::Tikz).unwrap();
    for token in [
        r"\fontsize{30bp}",
        r"\fontsize{33bp}",
        r"\fontsize{36bp}",
        "fill=gt225588",
        "opacity=0.6",
        "dash pattern=on 12bp off 6bp on 3bp off 6bp",
    ] {
        assert!(tex.contains(token), "{token}");
    }
    assert_eq!(
        body(&page, "ticksOnV")["strokes"].as_array().unwrap().len(),
        3
    );
    assert_eq!(
        body(&page, "parallelOnV")["strokes"][1]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        body(&page, "angleMark")["strokes"][0]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(body(&page, "v")["tail"].as_array().unwrap().len(), 4);
    let bytes = serde_json::to_vec(e.current().document()).unwrap();
    let saved = Scene::open(serde_json::from_slice(&bytes).unwrap()).unwrap();
    assert_eq!(DisplayList::build(&saved, None).unwrap().svg(), svg);
    apply(&mut e, json!({"op":"resetstyle","name":"t"})).unwrap();
    assert!(list(&e)
        .export(Format::Tikz)
        .unwrap()
        .contains(r"\fontsize{16.5bp}"));
    e.undo().unwrap();
    assert_eq!(list(&e).svg(), svg);
}

#[test]
fn invalid_styles_are_rejected_before_the_document_changes() {
    let mut e = drawing();
    let before = e.current().document().clone();
    for mut change in [
        json!({"name":"c"}),
        json!({"name":"c","width":0.24}),
        json!({"name":"c","fill":"red"}),
        json!({"name":"A","width":1}),
        json!({"name":"f","dash":"dotted"}),
        json!({"name":"A","fontSize":513}),
        json!({"name":"tri","arrow":"both"}),
        json!({"name":"c","dash":"zigzag"}),
        json!({"name":"c","opacity":null}),
        json!({"name":"v","arrow":"middle"}),
        json!({"name":"n","opacity":-0.1}),
        json!({"name":"l","fill":"#000000"}),
        json!({"name":"l","unknown":42,"width":1}),
    ] {
        change["op"] = "style".into();
        assert!(apply(&mut e, change.clone()).is_err(), "{change}");
        assert_eq!(e.current().document(), &before);
    }
    let mut corrupt = before;
    corrupt.objects.get_mut("tri").unwrap().style.opacity = Some(1.01);
    assert!(Scene::open(corrupt).is_err());
    apply(&mut e, json!({"op":"lock","name":"v","locked":true})).unwrap();
    assert!(apply(&mut e, json!({"op":"resetstyle","name":"v"})).is_err());
    assert!(apply(&mut e, json!({"op":"style","name":"v","arrow":"open"})).is_err());
}

#[test]
fn clipping_and_arrow_orientation_follow_the_view_and_endpoint_visibility() {
    let mut e = drawing();
    let initial = list(&e);
    let line = body(&initial, "l");
    assert_eq!(line["line"][0], 0.);
    assert_eq!(line["line"][2], 900.);
    let vertical = body(&initial, "n");
    assert_eq!(vertical["line"][1], 640.);
    assert_eq!(vertical["line"][3], 0.);
    apply(&mut e, json!({"op":"style","name":"v","arrow":"start"})).unwrap();
    let start = list(&e);
    let (x, _) = start.frame.project((0., 0.));
    assert_eq!(body(&start, "v")["arrow"][2], x + 9.);
    apply(
        &mut e,
        json!({"op":"visibility","name":"A","visible":false}),
    )
    .unwrap();
    let hidden = DisplayList::build(e.current(), Some(&start)).unwrap();
    assert_eq!(body(&hidden, "v")["arrow"][2], x);
    apply(&mut e, json!({"op":"style","name":"v","arrow":"open"})).unwrap();
    assert_eq!(body(&list(&e), "v")["open"], true);
    apply(&mut e, json!({"op":"style","name":"v","arrow":"none"})).unwrap();
    assert_eq!(body(&list(&e), "v")["line"][0], x);
    e.edit(
        vec![Edit::Move {
            name: "B".into(),
            x: 100.,
            y: 0.,
        }],
        false,
        |_, _| Ok(()),
    )
    .unwrap();
    let moved = DisplayList::build(e.current(), Some(&hidden)).unwrap();
    assert!(moved.nodes.values().all(|n| n.name() != "n"));
    assert_eq!(moved.svg(), list(&e).svg());
}

#[test]
fn point_radius_updates_marks_and_arrow_clearance_without_rewriting_geometry() {
    let mut e = drawing();
    let old = list(&e);
    let arrow_before = body(&old, "v");
    let source = e.current().document().source.clone();
    apply(&mut e, json!({"op":"style","name":"B","pointRadius":2.5})).unwrap();
    let page = DisplayList::build(e.current(), Some(&old)).unwrap();
    assert_eq!(page.svg(), list(&e).svg());
    assert_eq!(body(&page, "B")["circle"][2], 2.5);
    assert_ne!(body(&page, "v"), arrow_before);
    assert_eq!(e.current().document().source, source);
    let before = e.current().document().clone();
    for change in [
        json!({"op":"style","name":"B","pointRadius":0}),
        json!({"op":"style","name":"c","pointRadius":2}),
        json!({"op":"style","name":"f","pointRadius":2}),
    ] {
        assert!(apply(&mut e, change).is_err());
        assert_eq!(e.current().document(), &before);
    }
    let reopened = Scene::open(before).unwrap();
    assert_eq!(
        DisplayList::build(&reopened, None).unwrap().svg(),
        page.svg()
    );
    apply(&mut e, json!({"op":"resetstyle","name":"B"})).unwrap();
    assert_eq!(body(&list(&e), "B")["circle"][2], 7.5);
}

#[test]
fn component_opacity_edits_are_sparse_validated_and_round_trip() {
    let mut e = drawing();
    apply(&mut e, json!({"op":"style","name":"c","fill":"#123456","fillOpacity":0.2,"strokeOpacity":0.7,"opacity":0.9})).unwrap();
    apply(&mut e, json!({"op":"style","name":"v","strokeOpacity":0.4})).unwrap();
    let saved = e.current().document().clone();
    let bytes = serde_json::to_vec(&saved).unwrap();
    let reopened = Scene::open(serde_json::from_slice(&bytes).unwrap()).unwrap();
    assert_eq!(reopened.document(), &saved);
    let svg = DisplayList::build(&reopened, None).unwrap().svg();
    assert!(svg.contains(r#"fill-opacity="0.2" stroke-opacity="0.7""#));
    assert!(svg.contains(r#"fill-opacity="0.4" stroke-opacity="0.4""#)); // arrowheads are stroke
    for op in [
        json!({"op":"style","name":"c","fillOpacity":-0.01}),
        json!({"op":"style","name":"c","strokeOpacity":1.01}),
        json!({"op":"style","name":"c","strokeOpacity":null}),
        json!({"op":"style","name":"v","fillOpacity":0.5}),
        json!({"op":"style","name":"A","strokeOpacity":0.5}),
        json!({"op":"style","name":"f","fillOpacity":0.5}),
    ] {
        assert!(apply(&mut e, op).is_err());
        assert_eq!(e.current().document(), &saved);
    }
    apply(&mut e, json!({"op":"style","name":"c","fillOpacity":1})).unwrap();
    let item = &e.current().document().objects["c"];
    assert_eq!(item.style.fill_opacity, None);
    assert_eq!(item.style.stroke_opacity, Some(0.7));
    assert_eq!(item.style.opacity, Some(0.9));
    e.undo().unwrap();
    assert_eq!(e.current().document(), &saved);
}
