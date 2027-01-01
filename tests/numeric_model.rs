use graphtype::{Edit, Editor, Scene, Shape};

fn apply(source: &str) -> Edit {
    Edit::Apply {
        source: source.into(),
    }
}

fn commit(editor: &mut Editor, edits: Vec<Edit>) {
    editor.edit(edits, false, |_, _| Ok(())).unwrap();
}

const SOURCE: &str = "# forward refs, comments and nested commas\n\
f = plot(cs, max(a + a, sin(x) + sin), -6, 6) # sin a x\n\
a = scalar(if(1 < 2, sin + 3, 1/0)) # a\n\
cs = coords(O, -6, 6, -4, 4, 2, 3)\n\
O = (1, 2)\n\
sin = scalar(2)\n\
x = (1, 3)\n\
e = (2, 9)\n\
pi = (4, 2)\n";

#[test]
fn named_numeric_values_coordinate_mapping_and_reference_spans() {
    let mut editor = Editor::default();
    commit(&mut editor, vec![apply(SOURCE)]);
    let scene = editor.current();
    assert_eq!(scene.shape("a"), Some(Shape::Scalar(5.)));
    assert_eq!(scene.shape("sin"), Some(Shape::Scalar(2.)));
    assert_eq!(scene.shape("f"), Some(Shape::Function));
    assert_eq!(scene.shape("x"), Some(Shape::Point((1., 3.))));
    let Some(Shape::Coordinates(cs)) = scene.shape("cs") else {
        panic!("coordinate object")
    };
    assert_eq!(cs.map((2., -1.)), (5., -1.));
    assert_eq!(cs.corners(), [(-11., -10.), (13., 14.)]);
    assert_eq!(scene.dependents("sin").unwrap(), ["f", "a"]);
    assert!(scene.dependents("x").unwrap().is_empty());
    let original = scene.document().clone();
    // Rename an identifier which is also a function name. Only the variable
    // occurrence is replaced; the sin(x) function call and comments are intact.
    commit(
        &mut editor,
        vec![Edit::Rename {
            name: "sin".into(),
            to: "amplitude".into(),
        }],
    );
    assert_eq!(
        editor.current().document().source,
        SOURCE
            .replace("sin(x) + sin)", "sin(x) + amplitude)")
            .replace("if(1 < 2, sin + 3", "if(1 < 2, amplitude + 3")
            .replace("sin = scalar(2)", "amplitude = scalar(2)")
    );
    let renamed = editor.current().document().clone();
    assert_eq!(renamed.objects["amplitude"].id, original.objects["sin"].id);
    assert_eq!(
        Scene::open(renamed.clone()).unwrap().shape("a"),
        Some(Shape::Scalar(5.))
    );
    editor.undo().unwrap();
    assert_eq!(editor.current().document(), &original);

    // Copy a single plotted function plus its complete dependency closure,
    // paste remaps references including both occurrences of a and the local x
    // stays untouched (cannot accidentally become the geometry object x).
    let payload = editor.current().copy(&["f".into()]).unwrap();
    assert_eq!(payload.objects.len(), 5);
    assert!(!payload.objects.contains_key("x"));
    let names = editor.current().paste_names(&payload).unwrap();
    commit(
        &mut editor,
        vec![Edit::Paste {
            payload,
            offset: (10., -5.),
        }],
    );
    let pasted = editor.current();
    assert_eq!(pasted.shape(&names["f"]), Some(Shape::Function));
    assert_eq!(pasted.shape(&names["a"]), Some(Shape::Scalar(5.)));
    let Some(Shape::Coordinates(pcs)) = pasted.shape(&names["cs"]) else {
        panic!("pasted coordinates")
    };
    assert_eq!(pcs.origin, (11., -3.));
    assert!(pasted
        .document()
        .source
        .contains("max(a_2 + a_2, sin(x) + sin_2)"));
    assert_eq!(pasted.document().objects.len(), 13);
    let reopened = Scene::open(pasted.document().clone()).unwrap();
    assert_eq!(reopened.shape(&names["cs"]), Some(Shape::Coordinates(pcs)));
    editor.undo().unwrap();
    assert_eq!(editor.current().document(), &original);
    commit(
        &mut editor,
        vec![Edit::AppendDocument {
            document: original.clone(),
        }],
    );
    assert_eq!(editor.current().shape("f_2"), Some(Shape::Function));
    assert!(editor
        .current()
        .document()
        .source
        .contains("max(a_2 + a_2, sin(x) + sin_2)"));
    assert_eq!(editor.current().document().objects.len(), 16);
}

#[test]
fn numeric_errors_are_typed_and_hide_dependents_until_recovery() {
    let source =
        "f=plot(cs,b*x,-1,1)\nb=scalar(a+2)\na=scalar(4/2)\nO=(0,0)\ncs=coords(O,-1,1,-1,1,1,1)";
    let mut editor = Editor::default();
    commit(&mut editor, vec![apply(source)]);
    let before = editor.current().document().clone();
    let bad = source.replace("4/2", "4/0");
    let preview = editor
        .edit(vec![apply(&bad)], true, |s, _| {
            assert_eq!(s.shape("a"), None);
            assert_eq!(s.shape("b"), None);
            assert_eq!(s.shape("f"), None);
            assert_eq!(
                s.geometry_diagnostics(),
                vec![(before.objects["a"].id, 3, "division_by_zero")]
            );
            Ok(s.document().clone())
        })
        .unwrap();
    assert_eq!(editor.current().document(), &before);
    commit(&mut editor, vec![apply(&bad)]);
    assert_eq!(editor.current().document(), &preview);
    assert_eq!(Scene::open(preview).unwrap().shape("f"), None);
    commit(&mut editor, vec![apply(&source.replace("4/2", "4+2"))]);
    assert_eq!(editor.current().shape("a"), Some(Shape::Scalar(6.)));
    assert_eq!(editor.current().shape("b"), Some(Shape::Scalar(8.)));
    assert_eq!(editor.current().shape("f"), Some(Shape::Function));
    assert!(editor.current().geometry_diagnostics().is_empty());
    assert_eq!(
        editor.current().document().objects["f"].id,
        before.objects["f"].id
    );
    editor.undo().unwrap();
    assert_eq!(editor.current().shape("f"), None);

    // A mapping which is valid at the origin can collapse after a large
    // translation because adjacent world coordinates no longer differ in f64.
    let source = "O=(0,0)\ncs=coords(O,-1,1,-1,1,1e-13,1e-13)\nf=plot(cs,x,-1,1)";
    commit(&mut editor, vec![apply(source)]);
    let stable = editor.current().document().clone();
    commit(
        &mut editor,
        vec![Edit::Move {
            name: "O".into(),
            x: 8192.,
            y: 8192.,
        }],
    );
    let s = editor.current();
    assert_eq!(s.shape("cs"), None);
    assert_eq!(s.shape("f"), None);
    assert_eq!(
        s.geometry_diagnostics(),
        vec![(stable.objects["cs"].id, 2, "coordinate_range")]
    );
    editor.undo().unwrap();
    assert_eq!(editor.current().document(), &stable);
    assert_eq!(editor.current().shape("f"), Some(Shape::Function));
}

#[test]
fn invalid_numeric_source_is_atomic_and_bounded() {
    let mut e = Editor::default();
    commit(&mut e, vec![apply(SOURCE)]);
    let old = e.current().document().clone();
    let revision = e.revision();
    for source in [
        "a=scalar(x+1)",
        "x=scalar(1)",
        "pi=scalar(2)",
        "e=scalar(3)",
        "a=scalar(b+1)\nb=scalar(a+1)",
        "a=scalar(A)\nA=(0,0)",
        "a=scalar(unknown)",
        "a=scalar(if(1,2,3)",
        "a=scalar(1,2)",
        "O=(0,0)\ncs=coords(O,1,-1,-1,1,1,1)",
        "O=(0,0)\ncs=coords(O,-1,1,-1,1,-1,1)",
        "O=(0,0)\ncs=coords(O,-1,1,-1,1,NaN,1)",
        "O=(0,0)\ncs=coords(O,-1e308,1e308,-1,1,1,1)",
        "A=(0,0)\nB=(1,0)\nO=midpoint(A,B)\ncs=coords(O,-1,1,-1,1,1,1)",
        "O=(0,0)\na=scalar(1)\nf=plot(a,x,-1,1)",
        "O=(0,0)\ncs=coords(O,-1,1,-1,1,1,1)\nf=plot(cs,O*x,-1,1)",
        "O=(0,0)\ncs=coords(O,-1,1,-1,1,1,1)\nf=plot(cs,x,2,1)",
        "a=scalar(1)\nm=measure(a)",
        "O=(0,0)\ncs=coords(O,-1,1,-1,1,1,1)\nm=measure(cs)",
    ] {
        let error = e
            .edit(vec![apply(source)], false, |_, _| Ok(()))
            .expect_err(source);
        assert!(error.contains("Line"), "{source}: {error}");
        assert_eq!(e.current().document(), &old);
        assert_eq!(e.revision(), revision);
    }
    assert!(e
        .edit(
            vec![Edit::Rename {
                name: "a".into(),
                to: "pi".into()
            }],
            false,
            |_, _| Ok(())
        )
        .is_err());
    // Repeated lexical references count against the existing graph-edge budget.
    let mut source = "a=scalar(1)\n".to_owned();
    let expr = std::iter::repeat_n("a", 50).collect::<Vec<_>>().join("+");
    for i in 0..329 {
        source.push_str(&format!("v{i}=scalar({expr})\n"));
    }
    let err = e
        .edit(vec![apply(&source)], false, |_, _| Ok(()))
        .unwrap_err();
    assert!(err.contains("16384"), "{err}");
    assert_eq!(e.current().document(), &old);
    assert_eq!(e.revision(), revision);
}

#[test]
fn numeric_rename_preserves_utf8_crlf_constants_and_plot_local_symbols() {
    let original = "pi=(0,0)\r\ncs=coords(pi,-1,1,-1,1,1,1)\r\n\
                  a=scalar(2)\r\nb=scalar( a\u{a0}+ a + pi + e ) # 中文 a pi\r\n\
                  f=plot(cs, a\u{a0}*x + sin(pi), -1,1) # a x pi\r\n\
                  x=(3,4)\r\n";
    let mut editor = Editor::default();
    commit(&mut editor, vec![apply(original)]);
    let b = editor.current().shape("b");
    commit(
        &mut editor,
        vec![
            Edit::Rename {
                name: "pi".into(),
                to: "origin".into(),
            },
            Edit::Rename {
                name: "x".into(),
                to: "X".into(),
            },
            Edit::Rename {
                name: "a".into(),
                to: "alpha".into(),
            },
        ],
    );
    let expected = original
        .replace("pi=(0,0)", "origin=(0,0)")
        .replace("coords(pi,", "coords(origin,")
        .replace("x=(3,4)", "X=(3,4)")
        .replace("a=scalar(2)", "alpha=scalar(2)")
        .replace("a\u{a0}+ a", "alpha\u{a0}+ alpha")
        .replace("a\u{a0}*x", "alpha\u{a0}*x");
    assert_eq!(editor.current().document().source, expected);
    assert_eq!(editor.current().shape("b"), b);
    assert_eq!(editor.current().shape("f"), Some(Shape::Function));
    assert_eq!(
        Scene::open(editor.current().document().clone())
            .unwrap()
            .document()
            .source,
        expected
    );
}

#[test]
fn locked_numeric_expressions_allow_formatting_but_not_semantic_edits() {
    let source="O=(0,0)\ncs=coords(O,-5,5,-5,5,1,1)\na=scalar(2+3)\nb=scalar(a+a)\nf=plot(cs,b*sin(x),-5,5)";
    let mut editor = Editor::default();
    commit(
        &mut editor,
        vec![
            apply(source),
            Edit::Lock {
                name: "b".into(),
                locked: true,
            },
            Edit::Lock {
                name: "f".into(),
                locked: true,
            },
        ],
    );
    let formatted = source
        .replace("a+a", "a + a")
        .replace("b*sin(x)", "  b * sin( x )  ");
    commit(&mut editor, vec![apply(&formatted)]);
    assert_eq!(editor.current().document().source, formatted);
    let before = editor.current().document().clone();
    assert!(editor
        .edit(
            vec![apply(&formatted.replace("a + a", "a * a"))],
            false,
            |_, _| Ok(())
        )
        .is_err());
    assert!(editor
        .edit(
            vec![apply(&formatted.replace("sin( x )", "cos( x )"))],
            false,
            |_, _| Ok(())
        )
        .is_err());
    assert_eq!(editor.current().document(), &before);
}

#[test]
fn coordinate_and_total_expression_budgets_are_independent() {
    let mut e = Editor::default();
    let frames = (0..64)
        .map(|i| format!("c{i}=coords(O,-1,1,-1,1,1,1)\n"))
        .collect::<String>();
    let source = format!("O=(0,0)\n{frames}");
    commit(&mut e, vec![apply(&source)]);
    let before = e.current().document().clone();
    assert_eq!(before.objects.len(), 65);
    let error = e
        .edit(
            vec![Edit::Append {
                source: "overflow=coords(O,-1,1,-1,1,1,1)".into(),
            }],
            false,
            |_, _| Ok(()),
        )
        .unwrap_err();
    assert!(error.contains("64"), "{error}");
    assert_eq!(e.current().document(), &before);

    // 512 constant leaves + 511 additions + one unary negation =1024 AST
    // nodes, yet depth only 11 and zero dependency-reference slots.
    let mut expr = "1".to_owned();
    for _ in 0..9 {
        expr = format!("({expr}+{expr})");
    }
    expr = format!("-{expr}");
    assert_eq!(
        graphtype::numeric::Expr::parse(&expr).unwrap().node_count(),
        1024
    );
    let source = (0..128)
        .map(|i| format!("v{i}=scalar({expr})\n"))
        .collect::<String>();
    commit(&mut e, vec![apply(&source)]);
    let stable = e.current().document().clone();
    assert_eq!(stable.objects.len(), 128);
    assert_eq!(e.current().shape("v0"), Some(Shape::Scalar(-512.)));
    let error = e
        .edit(
            vec![Edit::Append {
                source: "overflow=scalar(1)".into(),
            }],
            false,
            |_, _| Ok(()),
        )
        .unwrap_err();
    assert!(error.contains("131072"), "{error}");
    assert_eq!(e.current().document(), &stable);
}
