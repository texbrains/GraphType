use graphtype::{ArrangeMode, Edit, Editor, Scene, Shape};

const LIMIT: usize = 8 * 1024 * 1024;

fn commit(editor: &mut Editor, edits: Vec<Edit>) {
    editor.edit(edits, false, |_, _| Ok(())).unwrap();
}

fn apply(source: &str) -> Edit {
    Edit::Apply {
        source: source.into(),
    }
}

fn point_move(name: &str, x: f64, y: f64) -> Edit {
    Edit::Move {
        name: name.into(),
        x,
        y,
    }
}

#[test]
fn source_characters_roundtrip_or_fail_before_commit() {
    let mut editor = Editor::default();
    let source = "# NBSP\u{a0} and tab\t\r\nA=(0,0)\r\nt=text(A,\"a\u{a0}b\")\n";
    commit(&mut editor, vec![apply(source)]);
    let before = editor.current().document().clone();
    assert_eq!(before.source, source);
    assert_eq!(Scene::open(before.clone()).unwrap().document(), &before);
    let revision = editor.revision();
    for ch in [
        '\r', '\u{2028}', '\u{2029}', '\u{fdd0}', '\u{fdd1}', '\0', '\u{1}', '\u{b}',
    ] {
        let bad = format!("# comment{ch}still comment\nA=(1,2)");
        let error = editor
            .edit(vec![apply(&bad)], false, |_, _| Ok(()))
            .unwrap_err();
        assert!(error.contains(&format!("U+{:04X}", ch as u32)), "{error}");
        assert_eq!(editor.current().document(), &before);
        assert_eq!(editor.revision(), revision);
        let mut bad_doc = before.clone();
        bad_doc.source = format!("# comment{ch}still comment\n{source}");
        assert!(Scene::open(bad_doc).is_err());
    }
    // Escaped NBSP is still ordinary source and is interpreted only by the
    // string grammar; the editor never converts the escape spelling.
    let escaped = r#"A=(0,0)
t=text(A,"a\u00a0b")"#;
    commit(&mut editor, vec![apply(escaped)]);
    assert_eq!(editor.current().document().source, escaped);
}

#[test]
fn exact_byte_budget_rejects_fast_and_group_edits_without_history_changes() {
    let mut editor = Editor::default();
    let initial = "A=(0,0)\nB=(9,0)\n#";
    let source = format!("{initial}{}", "x".repeat(LIMIT - initial.len()));
    assert_eq!(source.len(), LIMIT);
    commit(&mut editor, vec![apply(&source)]);
    let before = editor.current().document().clone();
    commit(
        &mut editor,
        vec![Edit::Visibility {
            name: "A".into(),
            visible: false,
        }],
    );
    editor.undo().unwrap();
    assert!(editor.can_redo());
    let revision = editor.revision();

    for (edits, preview) in [
        (vec![point_move("A", 10., 0.)], false),
        (vec![point_move("A", 0.01, 0.)], true),
        (
            vec![
                Edit::Visibility {
                    name: "A".into(),
                    visible: false,
                },
                point_move("B", 1.5, 0.),
            ],
            false,
        ),
        (
            vec![Edit::Translate {
                names: vec!["A".into(), "B".into()],
                delta: (0.5, 0.),
            }],
            false,
        ),
        (
            vec![Edit::Arrange {
                names: vec!["A".into(), "B".into()],
                mode: ArrangeMode::Hcenter,
            }],
            false,
        ),
        (
            vec![Edit::Append {
                source: "# extra".into(),
            }],
            false,
        ),
        (
            vec![Edit::Rename {
                name: "A".into(),
                to: "longer".into(),
            }],
            false,
        ),
    ] {
        let error = editor.edit(edits, preview, |_, _| Ok(())).unwrap_err();
        assert!(error.contains(&LIMIT.to_string()), "{error}");
        assert_eq!(editor.current().document(), &before);
        assert_eq!(editor.current().shape("A"), Some(Shape::Point((0., 0.))));
        assert_eq!(editor.revision(), revision);
        assert!(editor.can_undo() && editor.can_redo());
    }
    // A same-size coordinate edit still works and keeps text exactly at limit.
    commit(&mut editor, vec![point_move("A", 1., 0.)]);
    assert_eq!(editor.current().document().source.len(), LIMIT);
    assert_eq!(editor.current().shape("A"), Some(Shape::Point((1., 0.))));
    assert!(!editor.can_redo());
    editor.undo().unwrap();
    assert_eq!(editor.current().document(), &before);
}

#[test]
fn maximum_source_with_json_escaping_fits_native_file_budget() {
    let prefix = "A=(0,0)\n#";
    let mut source = prefix.to_owned();
    source.extend(std::iter::repeat_n(['"', '\\'], (LIMIT - prefix.len()) / 2).flatten());
    if source.len() < LIMIT {
        source.push('"');
    }
    assert_eq!(source.len(), LIMIT);
    let mut editor = Editor::default();
    commit(&mut editor, vec![apply(&source)]);
    let bytes = serde_json::to_vec(editor.current().document()).unwrap();
    assert!(bytes.len() >= LIMIT * 2 - 32);
    assert!(bytes.len() < 32 * 1024 * 1024);
    let restored = Scene::open(serde_json::from_slice(&bytes).unwrap()).unwrap();
    assert_eq!(restored.document(), editor.current().document());
}
