use graphtype::{Edit, Editor, Point, Scene, Shape};

fn create(source: &str) -> Editor {
    let mut editor = Editor::default();
    editor
        .edit(
            vec![Edit::Apply {
                source: source.into(),
            }],
            false,
            |_, _| Ok(()),
        )
        .unwrap();
    editor
}

fn line(scene: &Scene, name: &str) -> [Point; 2] {
    let Some(Shape::Line(pair)) = scene.shape(name) else {
        panic!("undefined {name}")
    };
    pair
}

fn signed_distance([a, b]: [Point; 2], p: Point) -> f64 {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    (x * (p.1 - a.1) - y * (p.0 - a.0)) / x.hypot(y)
}

#[test]
fn branches_are_signed_support_bisectors_not_triangle_interiors() {
    let mut e = create(
        "A=(1,0)\nB=(2,0)\nC=(0,2)\nD=(0,3)\ns=segment(A,B)\nt=arrow(C,D)\n\
         l=line(A,B)\nv=line(C,D)\nb=linebisector(s,t)\nk=linebisector(s,t,2)\n\
         O=intersect(b,k)\nR=bisector(B,A,D)",
    );
    let verify = |s: &Scene| {
        let a = line(s, "l");
        let b = line(s, "v");
        for (name, sign) in [("b", 1.), ("k", -1.)] {
            let pair = line(s, name);
            // The finite input extents do not meet. Their supporting bisectors
            // still meet at the supporting-line crossing.
            for p in pair {
                assert!((signed_distance(a, p) - sign * signed_distance(b, p)).abs() < 1e-9);
            }
        }
        assert_eq!(s.shape("O"), Some(Shape::Point((0., 0.))));
        let old_interior = line(s, "R");
        assert!(signed_distance(old_interior, (1., 0.)).abs() < 1e-9);
    };
    verify(e.current());
    let before = line(e.current(), "b");
    e.edit(
        vec![
            Edit::Move {
                name: "C".into(),
                x: 0.,
                y: 3.,
            },
            Edit::Move {
                name: "D".into(),
                x: 0.,
                y: 2.,
            },
        ],
        false,
        |s, _| {
            verify(s);
            Ok(())
        },
    )
    .unwrap();
    let swapped = line(e.current(), "k");
    assert!(signed_distance(swapped, before[1]).abs() < 1e-9);
    let reopened = Scene::open(e.current().document().clone()).unwrap();
    verify(&reopened);
}

#[test]
fn parallel_and_coincident_supports_are_undefined_and_recover() {
    let mut e = create("A=(0,0)\nB=(2,0)\nC=(0,1)\nD=(2,2)\nl=line(A,B)\nm=line(C,D)\np=linebisector(l,m)\nq=linebisector(l,m,2)\nX=intersect(p,q)");
    let original = e.current().document().clone();
    assert!(e.current().shape("X").is_some());
    e.edit(
        vec![Edit::Move {
            name: "D".into(),
            x: 2.,
            y: 1.,
        }],
        false,
        |s, _| {
            for n in ["p", "q", "X"] {
                assert!(s.shape(n).is_none());
            }
            Ok(())
        },
    )
    .unwrap();
    e.edit(
        vec![
            Edit::Move {
                name: "C".into(),
                x: 0.,
                y: 0.,
            },
            Edit::Move {
                name: "D".into(),
                x: 2.,
                y: 0.,
            },
        ],
        false,
        |s, _| {
            for n in ["p", "q", "X"] {
                assert!(s.shape(n).is_none());
            }
            Ok(())
        },
    )
    .unwrap();
    e.undo().unwrap();
    e.undo().unwrap();
    assert_eq!(e.current().document(), &original);
    assert!(e.current().shape("X").is_some());
    for suffix in ["r=linebisector(A,l)", "r=linebisector(l,m,3)"] {
        let source = format!("{}\n{suffix}", original.source);
        assert!(e
            .edit(vec![Edit::Apply { source }], false, |_, _| Ok(()))
            .is_err());
    }
}
