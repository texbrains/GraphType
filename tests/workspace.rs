use graphtype::{DisplayList, Edit, Editor, Format, Scene};
use serde_json::json;

#[test]
fn workspace_retains_off_page_lines_labels_and_deterministic_region_output() {
    let mut editor = Editor::default();
    editor
        .edit(
            vec![Edit::Apply {
                source:
                    "A=(-8,3)\nB=(8,3)\nL=line(A,B)\nC=(10,8)\nD=(11,8)\nM=line(C,D)\nP=(14,10)"
                        .into(),
            }],
            false,
            |_, _| Ok(()),
        )
        .unwrap();
    let mut document = editor.current().document().clone();
    document.frame = Some(graphtype::Frame {
        center: (0., 0.),
        scale: 100.,
    });
    editor.open(Scene::open(document).unwrap());
    let list = DisplayList::build_workspace(editor.current(), None).unwrap();
    let fixed = DisplayList::build(editor.current(), None).unwrap();
    assert!(list
        .nodes
        .values()
        .any(|n| n.name() == "M" && n.is_infinite_line()));
    assert!(!fixed.nodes.values().any(|n| n.name() == "M"));
    let bounds = list.automatic_region();
    assert!(bounds[0] < -350. && bounds[1] < -680. && bounds[2] > 1850.);
    let p = list
        .nodes
        .values()
        .find(|n| n.name() == "P" && n.layer == 3)
        .unwrap();
    let [l, t, r, b] = p.paint_bounds();
    assert!(l > 900. && b < 0. && r > l && b > t);
    // A crop beyond both defining endpoints still contains a mathematical line.
    let crop = [2000., -520., 2200., -440.];
    let image = list.export_region(Format::Svg, crop, Some(400.)).unwrap();
    assert!(
        image.contains("width=\"400\"")
            && image.contains("height=\"160\"")
            && image.contains("<line ")
    );
    assert!(list
        .pdf_region(crop, Some(400.))
        .unwrap()
        .starts_with(b"%PDF-"));
    assert_eq!(&list.emf_region(crop, Some(400.)).unwrap()[40..44], b" EMF");
    assert!(list
        .export_region(Format::Svg, [1., 1., 1., 2.], None)
        .is_err());
    let first = list.export_region(Format::Svg, bounds, None).unwrap();
    editor
        .edit(
            vec![Edit::Move {
                name: "C".into(),
                x: 9.,
                y: 7.,
            }],
            false,
            |_, _| Ok(()),
        )
        .unwrap();
    let cached = DisplayList::build_workspace(editor.current(), Some(&list)).unwrap();
    let fresh = DisplayList::build_workspace(editor.current(), None).unwrap();
    assert_eq!(cached.automatic_region(), fresh.automatic_region());
    assert_eq!(
        cached.export_region(Format::Svg, bounds, None).unwrap(),
        fresh.export_region(Format::Svg, bounds, None).unwrap()
    );
    editor.undo().unwrap();
    assert_eq!(
        DisplayList::build_workspace(editor.current(), Some(&cached))
            .unwrap()
            .export_region(Format::Svg, bounds, None)
            .unwrap(),
        first
    );
}

#[test]
fn new_region_request_does_not_change_document_or_undo() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_graphtype"))
        .arg("--session")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut request = |command: serde_json::Value| -> serde_json::Value {
        writeln!(input, "{command}").unwrap();
        serde_json::from_str(&output.next().unwrap().unwrap()).unwrap()
    };
    let first = request(json!({"op":"new","source":"A=(0,0)\nB=(1,0)\nl=line(A,B)"}));
    assert!(first["contentBounds"].is_array());
    let before = first["document"].clone();
    for format in ["svg", "svg-text", "svg-embedded", "tikz", "pdf", "emf"] {
        let result = request(json!({"op":"export","format":format,"region":"auto","width":300.}));
        assert_eq!(result["ok"], true, "{result}");
    }
    assert_eq!(
        request(json!({"op":"export","region":[0.,0.,0.,5.]}))["ok"],
        false
    );
    let after = request(json!({"op":"inspect"}));
    assert_eq!(after["document"], before);
    assert_eq!(after["canUndo"], false);
    drop(input);
    assert!(child.wait().unwrap().success());
}
