use graphtype::{DisplayList, Edit, Editor, Format, MathFont, Scene};

#[test]
fn mathematical_font_is_an_editable_document_property_and_invalidates_layout() {
    let mut editor = Editor::default();
    let source = r#"A=(0,0)
B=(3,1)
s=segment(A,B)
cs=coords(A,-2,2,-2,2,1,1)
f=plot(cs,sin(x),-2,2)
F=formula(B,"\\frac{\\alpha^2}{\\sqrt{x}}+\\sum_{k=0}^{n} k")
T=text(A,"Plain text 数学 $x^2$")
m=measure(s)"#;
    let original = editor
        .edit(
            vec![Edit::Apply {
                source: source.into(),
            }],
            false,
            |scene, _| DisplayList::build(scene, None),
        )
        .unwrap();
    let old_doc = editor.current().document().clone();
    assert!(serde_json::to_value(&old_doc)
        .unwrap()
        .get("mathFont")
        .is_none());
    let initial_svg = original.export(Format::Svg).unwrap();
    let initial_revision = editor.revision();
    let times = editor
        .edit(
            vec![Edit::MathFont {
                font: MathFont::Times,
            }],
            false,
            |scene, _| DisplayList::build(scene, Some(&original)),
        )
        .unwrap();
    assert_eq!(editor.revision(), initial_revision + 1);
    let times_doc = editor.current().document().clone();
    assert_eq!(times_doc.source, old_doc.source);
    assert_eq!(times_doc.objects, old_doc.objects);
    let times_json = serde_json::to_value(&times_doc).unwrap();
    assert_eq!(times_json["mathFont"], "times");
    let times_svg = times.export(Format::Svg).unwrap();
    assert_ne!(times_svg, initial_svg);
    // Retained layout and a cold open must agree, including automatic labels.
    let reopened = Scene::open(serde_json::from_value(times_json).unwrap()).unwrap();
    let cold = DisplayList::build(&reopened, None).unwrap();
    assert_eq!(cold.export(Format::Svg).unwrap(), times_svg);
    assert!(cold
        .export(Format::Tikz)
        .unwrap()
        .contains(r"\usepackage{newtxtext,newtxmath}"));
    assert_eq!(cold.pdf().unwrap(), times.pdf().unwrap());
    assert_eq!(cold.emf().unwrap(), times.emf().unwrap());
    editor.undo().unwrap();
    let undo = DisplayList::build(editor.current(), Some(&times)).unwrap();
    assert_eq!(undo.export(Format::Svg).unwrap(), initial_svg);
    editor.redo().unwrap();
    let redo = DisplayList::build(editor.current(), Some(&undo)).unwrap();
    assert_eq!(redo.export(Format::Svg).unwrap(), times_svg);
    let revision = editor.revision();
    editor
        .edit(
            vec![Edit::MathFont {
                font: MathFont::Times,
            }],
            false,
            |scene, _| DisplayList::build(scene, Some(&redo)),
        )
        .unwrap();
    assert_eq!(editor.revision(), revision);
}

#[test]
fn pure_native_text_is_independent_of_math_preset_and_unknown_presets_are_rejected() {
    let mut editor = Editor::default();
    let source = r#"A=(0,0)
T=text(A,"Text 中文 123")
"#;
    let old = editor
        .edit(
            vec![
                Edit::Apply {
                    source: source.into(),
                },
                Edit::PointLabel {
                    name: "A".into(),
                    visible: false,
                },
            ],
            false,
            |scene, _| DisplayList::build(scene, None),
        )
        .unwrap();
    let switched = editor
        .edit(
            vec![Edit::MathFont {
                font: MathFont::Times,
            }],
            false,
            |scene, _| DisplayList::build(scene, Some(&old)),
        )
        .unwrap();
    assert_eq!(old.svg(), switched.svg());
    let mut doc = serde_json::to_value(editor.current().document()).unwrap();
    doc["mathFont"] = "not-a-font".into();
    assert!(serde_json::from_value::<graphtype::Document>(doc).is_err());
}
