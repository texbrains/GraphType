use graphtype::{Circle, DisplayList, Edit, Editor, Format, Kind, Point, Scene, Shape};

const TRIPLES: [[&str; 4]; 16] = [
    ["X0", "C001", "C101", "C223"],
    ["X1", "C001", "C123", "C201"],
    ["X2", "C002", "C102", "C323"],
    ["X3", "C002", "C113", "C301"],
    ["X4", "C003", "C202", "C313"],
    ["X5", "C003", "C213", "C302"],
    ["X6", "C012", "C202", "C302"],
    ["X7", "C012", "C213", "C313"],
    ["X8", "C013", "C102", "C301"],
    ["X9", "C013", "C113", "C323"],
    ["X10", "C023", "C101", "C201"],
    ["X11", "C023", "C123", "C223"],
    ["X12", "C103", "C203", "C312"],
    ["X13", "C103", "C212", "C303"],
    ["X14", "C112", "C203", "C303"],
    ["X15", "C112", "C212", "C312"],
];
const CARRIERS: [[&str; 9]; 8] = [
    ["K0", "I00", "I10", "I23", "I32", "X0", "X2", "X5", "X12"],
    ["K1", "I00", "I13", "I20", "I31", "X1", "X3", "X4", "X12"],
    ["K2", "I01", "I11", "I22", "I32", "X0", "X6", "X9", "X15"],
    ["K3", "I01", "I12", "I21", "I31", "X1", "X7", "X8", "X15"],
    ["K4", "I02", "I11", "I20", "I30", "X3", "X6", "X10", "X14"],
    ["K5", "I02", "I12", "I23", "I33", "X2", "X7", "X11", "X14"],
    ["K6", "I03", "I10", "I21", "I30", "X5", "X8", "X10", "X13"],
    ["K7", "I03", "I13", "I22", "I33", "X4", "X9", "X11", "X13"],
];
const GROUPS: [[&str; 4]; 2] = [["K0", "K3", "K4", "K7"], ["K1", "K2", "K5", "K6"]];

fn drawing() -> Editor {
    let doc =
        serde_json::from_str(include_str!("../examples/complete_quadrilateral.gtype")).unwrap();
    Editor::new(Scene::open(doc).unwrap())
}

fn point(scene: &Scene, name: &str) -> Point {
    let Some(Shape::Point(p)) = scene.shape(name) else {
        panic!("missing point {name}");
    };
    p
}

fn circle(scene: &Scene, name: &str) -> Circle {
    let Some(Shape::Circle(c)) = scene.shape(name) else {
        panic!("missing circle {name}");
    };
    c
}

fn dist(p: Point, q: Point) -> f64 {
    (p.0 - q.0).hypot(p.1 - q.1)
}

fn on(p: Point, c: Circle, name: &str) {
    assert!(
        (dist(p, c.center) - c.radius).abs() < 1e-8 * c.radius.max(1.),
        "{name}: {p:?} not on {c:?}"
    );
}

fn power(p: Point, c: Circle) -> f64 {
    dist(p, c.center).powi(2) - c.radius.powi(2)
}

fn axis(a: Circle, b: Circle) -> [f64; 3] {
    let (x, y) = (
        2. * (b.center.0 - a.center.0),
        2. * (b.center.1 - a.center.1),
    );
    let z = b.center.0.powi(2) + b.center.1.powi(2)
        - b.radius.powi(2)
        - a.center.0.powi(2)
        - a.center.1.powi(2)
        + a.radius.powi(2);
    let n = x.hypot(y);
    assert!(n > 0.);
    let sign = if x < 0. { -1. } else { 1. };
    [x * sign / n, y * sign / n, z * sign / n]
}

fn verify(scene: &Scene) {
    let mut points = Vec::new();
    for i in 0..4 {
        for a in 0..4 {
            let name = format!("I{i}{a}");
            points.push(point(scene, &name));
            for b in a + 1..4 {
                let p = point(scene, &name);
                let q = point(scene, &format!("I{i}{b}"));
                let c = circle(scene, &format!("C{i}{a}{b}"));
                assert!(dist(c.center, ((p.0 + q.0) / 2., (p.1 + q.1) / 2.)) < 1e-8);
                assert!((c.radius - dist(p, q) / 2.).abs() < 1e-8);
            }
        }
    }
    for [name, a, b, c] in TRIPLES {
        let p = point(scene, name);
        for n in [a, b, c] {
            on(p, circle(scene, n), name);
        }
        points.push(p);
    }
    for i in 0..points.len() {
        for j in i + 1..points.len() {
            assert!(
                dist(points[i], points[j]) > 1e-7,
                "coincident expected distinct points {i} {j}"
            );
        }
    }
    for [name, rest @ ..] in CARRIERS {
        let c = circle(scene, name);
        for n in rest {
            on(point(scene, n), c, name);
        }
        let actual = points
            .iter()
            .filter(|&&p| (dist(p, c.center) - c.radius).abs() < 1e-8 * c.radius.max(1.))
            .count();
        assert_eq!(actual, 8, "{name}");
    }
    let m = point(scene, "M");
    for i in 0..4 {
        on(m, circle(scene, &format!("T{i}")), "Miquel");
    }
    let mut axes = Vec::new();
    for [a, b, c, d] in GROUPS {
        let first = circle(scene, a);
        let expected = axis(first, circle(scene, b));
        for n in [b, c, d] {
            let other = circle(scene, n);
            assert!((power(m, first) - power(m, other)).abs() < 1e-7);
            let actual = axis(first, other);
            for i in 0..3 {
                assert!((actual[i] - expected[i]).abs() < 1e-7, "radical axis {n}");
            }
        }
        assert!((expected[0] * m.0 + expected[1] * m.1 - expected[2]).abs() < 1e-7);
        axes.push(expected);
    }
    assert!((axes[0][0] * axes[1][0] + axes[0][1] * axes[1][1]).abs() < 1e-7);
}

#[test]
fn complete_quadrilateral_has_the_expected_circle_incidence() {
    let editor = drawing();
    let scene = editor.current();
    assert_eq!(
        scene
            .declarations()
            .iter()
            .filter(|d| matches!(d.kind, Kind::Point(..)))
            .count(),
        8
    );
    verify(scene);
    let m = point(scene, "M");
    assert!(dist(m, (3.1361277904492098, 2.215542497647597)) < 1e-8);
    assert!((power(m, circle(scene, "K0")) - 4.3498817009738815).abs() < 1e-7);
    assert!((power(m, circle(scene, "K1")) + 4.3498817009738815).abs() < 1e-7);
}

#[test]
fn nearby_endpoint_moves_preview_commit_reopen_and_undo() {
    let mut e = drawing();
    let original = e.current().document().clone();
    let initial = DisplayList::build(e.current(), None).unwrap();
    for (name, dx, dy) in [
        ("P0", 0.02, 0.03),
        ("Q1", -0.015, 0.025),
        ("P3", 0.01, -0.02),
    ] {
        let (x, y) = point(e.current(), name);
        let edits = || {
            vec![Edit::Move {
                name: name.into(),
                x: x + dx,
                y: y + dy,
            }]
        };
        let previous = e.current().document().clone();
        let preview = e
            .edit(edits(), true, |s, _| {
                verify(s);
                Ok(s.document().clone())
            })
            .unwrap();
        assert_eq!(e.current().document(), &previous);
        e.edit(edits(), false, |s, _| {
            verify(s);
            Ok(())
        })
        .unwrap();
        assert_eq!(e.current().document(), &preview);
        let reopened = Scene::open(preview).unwrap();
        verify(&reopened);
        let full = DisplayList::build(e.current(), None).unwrap();
        let incremental = DisplayList::build(e.current(), Some(&initial)).unwrap();
        assert_eq!(
            full.export(Format::Svg).unwrap(),
            incremental.export(Format::Svg).unwrap()
        );
        e.undo().unwrap();
        assert_eq!(e.current().document(), &original);
        verify(e.current());
    }
}

#[test]
fn similarity_and_collapsed_line_preserve_construction_identity() {
    let mut e = drawing();
    let initial = e.current().document().clone();
    let image = DisplayList::build(e.current(), None)
        .unwrap()
        .export(Format::Svg)
        .unwrap();
    let names = ["P0", "Q0", "P1", "Q1", "P2", "Q2", "P3", "Q3"];
    let transform = |p: Point| (40. - 3. * p.1, -12. + 3. * p.0);
    let before_m = point(e.current(), "M");
    let edits = names
        .into_iter()
        .map(|name| {
            let (x, y) = transform(point(e.current(), name));
            Edit::Move {
                name: name.into(),
                x,
                y,
            }
        })
        .collect();
    e.edit(edits, false, |s, _| {
        verify(s);
        Ok(())
    })
    .unwrap();
    assert!(dist(point(e.current(), "M"), transform(before_m)) < 1e-8);
    e.undo().unwrap();
    let (x, y) = point(e.current(), "P0");
    e.edit(
        vec![Edit::Move {
            name: "Q0".into(),
            x,
            y,
        }],
        false,
        |_, _| Ok(()),
    )
    .unwrap();
    assert!(e.current().shape("L0").is_none());
    assert!(e.current().shape("I10").is_none());
    assert!(e.current().shape("I00").is_some());
    assert!(e.current().shape("K0").is_none());
    assert!(e.current().shape("M").is_none());
    e.undo().unwrap();
    verify(e.current());
    assert_eq!(e.current().document(), &initial);
    let restored = DisplayList::build(e.current(), None).unwrap();
    assert_eq!(restored.export(Format::Svg).unwrap(), image);
    assert!(restored
        .export(Format::Tikz)
        .unwrap()
        .contains("\\begin{tikzpicture}"));
}

#[test]
fn common_intersections_follow_reflected_configuration() {
    let mut e = drawing();
    let m = point(e.current(), "M");
    let edits = ["P0", "Q0", "P1", "Q1", "P2", "Q2", "P3", "Q3"]
        .into_iter()
        .map(|name| {
            let (x, y) = point(e.current(), name);
            Edit::Move {
                name: name.into(),
                x: -x,
                y,
            }
        })
        .collect();
    e.edit(edits, false, |s, _| {
        verify(s);
        Ok(())
    })
    .unwrap();
    assert!(dist(point(e.current(), "M"), (-m.0, m.1)) < 1e-8);
}

#[test]
fn directed_branches_survive_parallel_chamber_crossing_and_endpoint_reversal() {
    let mut e = drawing();
    let original = e.current().document().clone();
    let initial = DisplayList::build(e.current(), None).unwrap();
    let move_q0 = |x, y| {
        vec![Edit::Move {
            name: "Q0".into(),
            x,
            y,
        }]
    };
    // L0 is exactly parallel to L1 in the intermediate pose.
    e.edit(move_q0(7., 4.), true, |s, _| {
        assert!(s.shape("V01").is_none());
        assert!(s.shape("B2a").is_none());
        assert!(s.shape("B3a").is_none());
        assert!(s.shape("I20").is_none());
        assert!(s.shape("K0").is_none());
        assert!(s.shape("M").is_none());
        let incremental = DisplayList::build(s, Some(&initial)).unwrap();
        let full = DisplayList::build(s, None).unwrap();
        assert_eq!(incremental.export(Format::Svg), full.export(Format::Svg));
        Ok(())
    })
    .unwrap();
    assert_eq!(e.current().document(), &original);
    // Reproducer: internal/excenter indices used to swap here, leaving three
    // points on each nominal eight-point circle and unequal Miquel powers.
    let preview = e
        .edit(move_q0(7., 5.), true, |s, _| {
            verify(s);
            Ok(s.document().clone())
        })
        .unwrap();
    e.edit(move_q0(7., 5.), false, |s, _| {
        verify(s);
        Ok(())
    })
    .unwrap();
    assert_eq!(e.current().document(), &preview);
    verify(&Scene::open(preview).unwrap());
    let full = DisplayList::build(e.current(), None).unwrap();
    let incremental = DisplayList::build(e.current(), Some(&initial)).unwrap();
    assert_eq!(
        incremental.export(Format::Svg).unwrap(),
        full.export(Format::Svg).unwrap()
    );
    e.undo().unwrap();
    verify(e.current());
    assert_eq!(e.current().document(), &original);
    // Reverse every line direction, preserving the signed-distance branches.
    let before = e.current().clone();
    let names = ["P0", "Q0", "P1", "Q1", "P2", "Q2", "P3", "Q3"];
    let edits = names
        .chunks_exact(2)
        .flat_map(|pair| {
            let a = point(&before, pair[0]);
            let b = point(&before, pair[1]);
            [
                Edit::Move {
                    name: pair[0].into(),
                    x: b.0,
                    y: b.1,
                },
                Edit::Move {
                    name: pair[1].into(),
                    x: a.0,
                    y: a.1,
                },
            ]
        })
        .collect();
    e.edit(edits, false, |s, _| {
        verify(s);
        for [n, ..] in TRIPLES {
            assert!(dist(point(s, n), point(&before, n)) < 1e-8);
        }
        Ok(())
    })
    .unwrap();
    e.undo().unwrap();
    // Reversing one supporting line permutes signed-distance classes, but
    // the fixed cross-triangle incidence system stays valid.
    let a = point(e.current(), "P0");
    let b = point(e.current(), "Q0");
    e.edit(
        vec![
            Edit::Move {
                name: "P0".into(),
                x: b.0,
                y: b.1,
            },
            Edit::Move {
                name: "Q0".into(),
                x: a.0,
                y: a.1,
            },
        ],
        false,
        |s, _| {
            verify(s);
            Ok(())
        },
    )
    .unwrap();
}

#[test]
fn exact_three_line_concurrency_does_not_leave_stale_diameter_circles() {
    let mut e = drawing();
    let original = e.current().document().clone();
    let initial = DisplayList::build(e.current(), None).unwrap();
    // The first three oriented lines share an exactly representable origin.
    let edits = [
        ("P0", 0., 0.),
        ("Q0", 1., 0.),
        ("P1", 0., 0.),
        ("Q1", 1., 1.),
        ("P2", 0., 0.),
        ("Q2", 1., -1.),
        ("P3", 2., -2.),
        ("Q3", 2., 2.),
    ]
    .into_iter()
    .map(|(name, x, y)| Edit::Move {
        name: name.into(),
        x,
        y,
    })
    .collect();
    e.edit(edits, false, |s, _| {
        for n in ["V01", "V02", "V12", "I30", "I31", "I32", "I33"] {
            assert_eq!(s.shape(n), Some(Shape::Point((0., 0.))), "{n}");
        }
        for n in ["C301", "C302", "C303", "C312", "C313", "C323", "T3"] {
            assert!(s.shape(n).is_none(), "{n}");
        }
        let full = DisplayList::build(s, None).unwrap();
        let incremental = DisplayList::build(s, Some(&initial)).unwrap();
        assert_eq!(
            incremental.export(Format::Svg).unwrap(),
            full.export(Format::Svg).unwrap()
        );
        Ok(())
    })
    .unwrap();
    e.undo().unwrap();
    verify(e.current());
    assert_eq!(e.current().document(), &original);
}
