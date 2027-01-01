use graphtype::{Circle, DisplayList, Edit, Editor, Format, Kind, Point, Scene, Shape};

fn drawing() -> Editor {
    let doc = serde_json::from_str(include_str!("../examples/feuerbach.gtype")).unwrap();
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

fn distance(p: Point, q: Point) -> f64 {
    (p.0 - q.0).hypot(p.1 - q.1)
}

fn area2(p: Point, q: Point, r: Point) -> f64 {
    (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
}

fn verify(scene: &Scene) {
    let [a, b, c] = ["A", "B", "C"].map(|name| point(scene, name));
    let sides = [(b, c), (c, a), (a, b)];
    let [u, v, w] = sides.map(|(p, q)| distance(p, q));
    let area = area2(a, b, c);
    let radius = u * v * w / (2. * area.abs());
    let close = |name: &str, value: f64, expected: f64| {
        assert!(
            (value - expected).abs() < 1e-9 * u.max(v).max(w),
            "{name}: {value} expected {expected} for {a:?}, {b:?}, {c:?}"
        );
    };
    let nine = circle(scene, "nine");
    let n = point(scene, "N");
    close("N", distance(n, nine.center), 0.);
    close("nine", nine.radius, radius / 2.);
    for p in [a, b, c] {
        close("O", distance(point(scene, "O"), p), radius);
    }
    for name in ["Ma", "Mb", "Mc", "Da", "Db", "Dc", "Ha", "Hb", "Hc"] {
        close(name, distance(n, point(scene, name)), nine.radius);
    }

    // Signed distances to the three sidelines distinguish all four centers
    // without computing a single angle bisector or line intersection.
    for (name, center, contact, outside) in [
        ("inner", "I", "F", None),
        ("exA", "Ia", "Fa", Some(0)),
        ("exB", "Ib", "Fb", Some(1)),
        ("exC", "Ic", "Fc", Some(2)),
    ] {
        let circle = circle(scene, name);
        let j = point(scene, center);
        close(center, distance(circle.center, j), 0.);
        for (i, (p, q)) in sides.into_iter().enumerate() {
            let height = area.signum() * area2(p, q, j) / distance(p, q);
            let sign = if outside == Some(i) { -1. } else { 1. };
            close(name, height, sign * circle.radius);
        }
        let d = distance(n, j);
        let sign = if outside.is_some() { 1. } else { -1. };
        close(name, d, nine.radius + sign * circle.radius);
        let t = point(scene, contact);
        close(contact, distance(n, t), nine.radius);
        close(contact, distance(j, t), circle.radius);
        close(contact, area2(n, j, t) / d, 0.);
    }
}

fn moves(vertices: [Point; 3]) -> Vec<Edit> {
    ["A", "B", "C"]
        .into_iter()
        .zip(vertices)
        .map(|(name, (x, y))| Edit::Move {
            name: name.into(),
            x,
            y,
        })
        .collect()
}

#[test]
fn nine_points_and_four_contacts_survive_drag_and_reopen() {
    let mut editor = drawing();
    let free = editor
        .current()
        .declarations()
        .iter()
        .filter(|d| matches!(d.kind, Kind::Point(..)))
        .count();
    assert_eq!(free, 3);
    verify(editor.current());
    for vertices in [
        [(2., 5.), (0., 0.), (8., 0.)],
        [(2., -5.), (0., 0.), (8., 0.)],
        [(68., -54.), (0., -19.), (37., 17.)],
        [(-2., 1.), (0., 0.), (8., 0.)],
        [(0., 0.), (3., 0.), (0., 4.)],
        [(0., 0.), (0.003, 0.), (0., 0.004)],
    ] {
        let before = editor.current().document().clone();
        let preview = editor
            .edit(moves(vertices), true, |scene, _| {
                verify(scene);
                Ok(scene.document().clone())
            })
            .unwrap();
        assert_eq!(editor.current().document(), &before);
        editor.edit(moves(vertices), false, |_, _| Ok(())).unwrap();
        let scene = editor.current();
        assert_eq!(scene.document(), &preview);
        assert_eq!(["A", "B", "C"].map(|name| point(scene, name)), vertices);
        verify(scene);
        let reopened = Scene::open(preview).unwrap();
        for decl in scene.declarations() {
            assert_eq!(
                scene.shape(&decl.name),
                reopened.shape(&decl.name),
                "{}",
                decl.name
            );
        }
    }
}

#[test]
fn triangle_with_sides_13_14_15_has_rational_contacts() {
    let mut editor = drawing();
    editor
        .edit(
            moves([(5., 12.), (0., 0.), (14., 0.)]),
            false,
            |_, _| Ok(()),
        )
        .unwrap();
    let scene = editor.current();
    verify(scene);
    for (name, expected) in [
        ("F", (6., 8.)),
        ("Fa", (1672. / 257., -24. / 257.)),
        ("Fb", (2709. / 289., 1792. / 289.)),
        ("Fc", (553. / 233., 1344. / 233.)),
    ] {
        assert!(distance(point(scene, name), expected) < 1e-10, "{name}");
    }
}

#[test]
fn close_to_equilateral_tangency_has_one_root_but_coincident_circles_have_none() {
    let mut editor = drawing();
    let seconds = ["inner", "exA", "exB", "exC"].map(|name| Edit::Append {
        source: format!("second_{name}=intersect(nine,{name},2)"),
    });
    editor.edit(seconds.into(), false, |_, _| Ok(())).unwrap();
    for apex in [(0.999, 1.725), (1., 1.7420508075688772)] {
        editor
            .edit(moves([(0., 0.), (2., 0.), apex]), false, |_, _| Ok(()))
            .unwrap();
        verify(editor.current());
        for name in ["inner", "exA", "exB", "exC"] {
            assert_eq!(editor.current().shape(&format!("second_{name}")), None);
        }
    }
    let equilateral = [(0., 0.), (6., 0.), (3., 3. * 3_f64.sqrt())];
    editor
        .edit(moves(equilateral), false, |_, _| Ok(()))
        .unwrap();
    for name in ["F", "second_inner"] {
        assert_eq!(editor.current().shape(name), None);
    }
    for name in ["Fa", "Fb", "Fc"] {
        point(editor.current(), name);
    }
}

#[test]
fn collapse_and_undo_restore_the_original_publication() {
    let mut editor = drawing();
    let before = editor.current().document().clone();
    let page = DisplayList::build(editor.current(), None).unwrap();
    editor
        .edit(moves([(0., 0.), (2., 0.), (4., 0.)]), false, |_, _| Ok(()))
        .unwrap();
    for name in ["nine", "F", "Fa", "Fb", "Fc"] {
        assert_eq!(editor.current().shape(name), None);
    }
    let flat = DisplayList::build(editor.current(), Some(&page)).unwrap();
    editor.undo().unwrap();
    verify(editor.current());
    assert_eq!(editor.current().document(), &before);
    let recovered = DisplayList::build(editor.current(), Some(&flat)).unwrap();
    assert_eq!(
        recovered.export(Format::Svg).unwrap(),
        page.export(Format::Svg).unwrap()
    );
}

#[test]
fn translated_feuerbach_contacts_remain_single_roots() {
    let mut editor = drawing();
    let seconds = ["inner", "exA", "exB", "exC"].map(|name| Edit::Append {
        source: format!("second_{name}=intersect(nine,{name},2)"),
    });
    editor.edit(seconds.into(), false, |_, _| Ok(())).unwrap();
    for name in ["inner", "exA", "exB", "exC"] {
        editor.edit(vec![Edit::Append {
            source: format!("reverse_{name}=intersect({name},nine)\nreverse_second_{name}=intersect({name},nine,2)"),
        }],false,|_,_|Ok(())).unwrap();
    }
    let cases = [
        [(0.625, 1.5), (0., 0.), (1.75, 0.)],
        [(5., 12.), (0., 0.), (14., 0.)],
        [(2., 5.), (0., 0.), (8., 0.)],
        [(0., 0.), (3., 0.), (0., 4.)],
        [(0., 0.), (0.003, 0.), (0., 0.004)],
        [(0., 0.), (2., 0.), (1., 1.7420508075688772)],
    ];
    for base in cases {
        for shift in [
            (8192., 8192.),
            (-8192., 8192.),
            (8192., -8192.),
            (-8192., -8192.),
        ] {
            for reflect in [1., -1.] {
                let vertices = base.map(|(x, y)| (shift.0 + x, shift.1 + reflect * y));
                editor.edit(moves(vertices), false, |_, _| Ok(())).unwrap();
                let scene = editor.current();
                verify(scene);
                let reopened = Scene::open(scene.document().clone()).unwrap();
                for (name, contact) in [("inner", "F"), ("exA", "Fa"), ("exB", "Fb"), ("exC", "Fc")]
                {
                    assert_eq!(
                        scene.shape(&format!("second_{name}")),
                        None,
                        "{vertices:?} {name}"
                    );
                    assert_eq!(
                        scene.shape(&format!("reverse_second_{name}")),
                        None,
                        "{vertices:?} {name} reversed"
                    );
                    assert!(
                        distance(
                            point(scene, contact),
                            point(scene, &format!("reverse_{name}"))
                        ) < 1e-10
                    );
                    assert_eq!(
                        scene.shape(contact),
                        reopened.shape(contact),
                        "{vertices:?} {name} reopen"
                    );
                }
            }
        }
    }
    // Rounding a perfectly equilateral triangle's apex at a large
    // translation must not invent a unique internal contact.
    for shift in [(8192., 8192.), (-8192., -8192.)] {
        let vertices =
            [(0., 0.), (6., 0.), (3., 3. * 3_f64.sqrt())].map(|(x, y)| (shift.0 + x, shift.1 + y));
        editor.edit(moves(vertices), false, |_, _| Ok(())).unwrap();
        for name in ["F", "second_inner", "reverse_inner", "reverse_second_inner"] {
            assert_eq!(editor.current().shape(name), None, "{vertices:?} {name}");
        }
        for name in ["Fa", "Fb", "Fc"] {
            point(editor.current(), name);
        }
    }
}
