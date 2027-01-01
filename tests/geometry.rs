use graphtype::{Edit, Editor, Point, Scene, Shape};

fn edit(editor: &mut Editor, edit: Edit) -> Result<(), String> {
    editor.edit(vec![edit], false, |_, _| Ok(()))
}

fn drawing(source: &str) -> Editor {
    let mut editor = Editor::default();
    edit(
        &mut editor,
        Edit::Apply {
            source: source.into(),
        },
    )
    .unwrap();
    editor
}

fn move_to(editor: &mut Editor, name: &str, (x, y): Point) {
    edit(
        editor,
        Edit::Move {
            name: name.into(),
            x,
            y,
        },
    )
    .unwrap();
    let scene = editor.current();
    let opened = Scene::open(scene.document().clone()).unwrap();
    for decl in scene.declarations() {
        assert_eq!(
            scene.shape(&decl.name),
            opened.shape(&decl.name),
            "{}",
            decl.name
        );
    }
}

fn check_point(editor: &Editor, name: &str, (x, y): Point) {
    let Some(Shape::Point((a, b))) = editor.current().shape(name) else {
        panic!("missing point {name}");
    };
    assert!(
        (x - a).hypot(y - b) < 1e-9,
        "{name}: ({a}, {b}) expected ({x}, {y})"
    );
}

#[test]
fn forward_references_use_supporting_lines_but_clip_intersections() {
    let mut editor = drawing(
        "H=foot(P,s)\nX=intersect(l,n)\nY=intersect(n,s)\nZ=intersect(v,t)\n\
         n=perpendicular(P,s)\nt=parallel(P,l)\nv=line(A,C)\ns=arrow(A,B)\nl=line(A,B)\n\
         A=(0,0)\nB=(2,0)\nC=(0,1)\nP=(3,4)",
    );
    check_point(&editor, "H", (3., 0.));
    check_point(&editor, "X", (3., 0.));
    check_point(&editor, "Z", (0., 4.));
    assert_eq!(editor.current().shape("Y"), None);
    move_to(&mut editor, "B", (3., 0.));
    check_point(&editor, "Y", (3., 0.));
    move_to(&mut editor, "B", (0., 0.));
    for name in ["s", "l", "H", "X", "Y", "Z", "n", "t"] {
        assert_eq!(editor.current().shape(name), None, "{name}");
    }
    move_to(&mut editor, "B", (3., 4.));
    check_point(&editor, "Y", (3., 4.));
}

#[test]
fn intersections_follow_line_direction_and_count_only_points_on_a_segment() {
    let editor = drawing(
        "O=(0,0)\nR=(3,0)\nP=(5,0)\nc=circle(O,R)\nl=line(P,O)\ns=segment(O,R)\n\
         A=intersect(c,l)\nB=intersect(l,c,2)\nC=intersect(s,c,1)\nD=intersect(s,c,2)\n\
         v=perpendicular(R,s)\nE=intersect(v,c)\nF=intersect(c,v,2)\nG=intersect(s,v,2)",
    );
    check_point(&editor, "A", (3., 0.));
    check_point(&editor, "B", (-3., 0.));
    check_point(&editor, "C", (3., 0.));
    check_point(&editor, "E", (3., 0.));
    for name in ["D", "F", "G"] {
        assert_eq!(editor.current().shape(name), None, "{name}");
    }
}

#[test]
fn circle_intersections_have_oriented_branches_and_recover_after_tangency() {
    let mut editor = drawing(
        "O=(0,0)\nR=(5,0)\nP=(6,0)\nQ=(11,0)\nc=circle(O,R)\nd=circle(P,Q)\n\
         A=intersect(c,d)\nB=intersect(c,d,2)\nC=intersect(d,c)\nM=midpoint(A,B)",
    );
    check_point(&editor, "A", (3., 4.));
    check_point(&editor, "B", (3., -4.));
    check_point(&editor, "C", (3., -4.));
    move_to(&mut editor, "Q", (7., 0.));
    check_point(&editor, "A", (5., 0.));
    assert_eq!(editor.current().shape("B"), None);
    assert_eq!(editor.current().shape("M"), None);
    move_to(&mut editor, "P", (0., 0.));
    assert_eq!(editor.current().shape("A"), None);
    move_to(&mut editor, "P", (6., 0.));
    move_to(&mut editor, "Q", (11., 0.));
    check_point(&editor, "M", (3., 0.));
}

#[test]
fn tangent_contacts_recover_with_their_ids_and_labels_after_dragging_inside() {
    let mut editor = drawing(
        "O=(0,0)\nR=(3,0)\nP=(5,0)\nc=circle(O,R)\n\
         u=tangent(P,c)\nv=tangent(P,c,2)\nT=intersect(u,c)\nU=foot(O,v)\n\
         s=segment(T,U)\nf=formula(s,\"d\")\nm=ticks(s)",
    );
    let objects = editor.current().document().objects.clone();
    check_point(&editor, "T", (1.8, 2.4));
    check_point(&editor, "U", (1.8, -2.4));
    move_to(&mut editor, "P", (3., 0.));
    check_point(&editor, "T", (3., 0.));
    assert_eq!(editor.current().shape("v"), None);
    move_to(&mut editor, "P", (2., 0.));
    for name in ["u", "v", "T", "U", "s", "f", "m"] {
        assert_eq!(editor.current().shape(name), None, "{name}");
    }
    assert_eq!(
        editor.current().dependents("v").unwrap(),
        ["U", "s", "f", "m"]
    );
    move_to(&mut editor, "P", (5., 0.));
    assert!(matches!(
        editor.current().shape("f"),
        Some(Shape::Formula(_))
    ));
    assert!(matches!(
        editor.current().shape("m"),
        Some(Shape::Ticks(_, 1, false))
    ));
    assert_eq!(editor.current().document().objects, objects);
}

#[test]
fn bisector_splits_the_interior_angle_and_marks_follow_the_vertex() {
    let mut editor = drawing(
        "A=(4,0)\nB=(0,0)\nC=(0,3)\nv=bisector(A,B,C)\ns=segment(A,C)\n\
         H=intersect(s,v)\na=angle(A,B,C)\nr=rightangle(A,B,C)\nm=parallelmark(s,3)",
    );
    check_point(&editor, "H", (12. / 7., 12. / 7.));
    assert!(matches!(
        editor.current().shape("r"),
        Some(Shape::Angle(_, true))
    ));
    assert!(matches!(
        editor.current().shape("m"),
        Some(Shape::Ticks(_, 3, true))
    ));
    for sign in [1., -1.] {
        move_to(&mut editor, "C", (-3., sign * 4.));
        check_point(&editor, "H", (8. / 9., sign * 16. / 9.));
        assert!(matches!(
            editor.current().shape("a"),
            Some(Shape::Angle(_, false))
        ));
        assert_eq!(editor.current().shape("r"), None);
    }
    move_to(&mut editor, "C", (-1., 0.));
    for name in ["a", "r", "v", "H"] {
        assert_eq!(editor.current().shape(name), None, "{name}");
    }
}

#[test]
fn renaming_preserves_branch_literals_comments_and_editable_coordinate_spans() {
    let mut editor = drawing(
        "A=(0,0)\nm=ticks(s ,  2) # s\nn=parallelmark(s)\nB=(4,0)\n\
         s=segment(A,B)\nc=circle(A,B)\nT=intersect(c, s , 1)",
    );
    edit(
        &mut editor,
        Edit::Rename {
            name: "s".into(),
            to: "edge".into(),
        },
    )
    .unwrap();
    move_to(&mut editor, "A", (-12., 0.));
    move_to(&mut editor, "B", (13., 0.));
    let scene = editor.current();
    assert_eq!(
        scene.document().source,
        "A=(-12,0)\nm=ticks(edge ,  2) # s\nn=parallelmark(edge)\nB=(13,0)\n\
         edge=segment(A,B)\nc=circle(A,B)\nT=intersect(c, edge , 1)"
    );
    assert_eq!(scene.declarations()[1].kind.references(), ["edge"]);
    assert_eq!(scene.declarations()[6].kind.references(), ["c", "edge"]);
    check_point(&editor, "T", (13., 0.));
}

#[test]
fn invalid_reference_types_and_options_are_rejected_at_the_declaration() {
    let mut editor = drawing("A=(0,0)\nB=(1,0)\ns=segment(A,B)\nc=circle(A,B)");
    for expr in [
        "line(A,s)",
        "parallel(A,c)",
        "foot(s,A)",
        "tangent(A,s)",
        "tangent(A,c,3)",
        "intersect(s,A)",
        "intersect(c,s,0)",
        "intersect(c,s,1,2)",
        "bisector(A,B,s)",
        "angle(A,s,B)",
        "ticks(c)",
        "ticks(s,4)",
        "parallelmark(s,-1)",
        "parallelmark(s,)",
    ] {
        let error = edit(
            &mut editor,
            Edit::Append {
                source: format!("X={expr}"),
            },
        )
        .unwrap_err();
        assert!(error.contains("Line 5:"), "{expr}: {error}");
    }
    let cycle = edit(
        &mut editor,
        Edit::Append {
            source: "X=foot(A,l)\nl=line(X,B)".into(),
        },
    )
    .unwrap_err();
    assert!(cycle.contains("X -> l -> X"), "{cycle}");
}

#[test]
fn common_intersection_selects_by_incidence_and_rejects_ambiguity() {
    let mut editor = drawing(
        "O=(0,0)\nR=(3,0)\nL=(-3,0)\nA=(3,-2)\nB=(3,2)\nc=circle(O,R)\n\
         duplicate=circle(O,R)\nh=line(L,R)\nv=line(A,B)\ns=segment(A,B)\n\
         P=common(c,h,v)\nQ=common(v,c,h)\nT=common(c,duplicate,v)\nU=common(c,h,s)\n\
         ambiguous=common(c,duplicate,h)\ninfinite=common(c,c,duplicate)",
    );
    for n in ["P", "Q", "T", "U"] {
        check_point(&editor, n, (3., 0.));
    }
    for n in ["ambiguous", "infinite"] {
        assert!(editor.current().shape(n).is_none());
    }
    editor
        .edit(
            vec![
                Edit::Move {
                    name: "A".into(),
                    x: -3.,
                    y: -2.,
                },
                Edit::Move {
                    name: "B".into(),
                    x: -3.,
                    y: 2.,
                },
            ],
            false,
            |_, _| Ok(()),
        )
        .unwrap();
    for n in ["P", "Q", "T", "U"] {
        check_point(&editor, n, (-3., 0.));
    }
    // The circle and vertical supporting line intersect twice, but neither
    // intersection lies on the third (horizontal line).
    move_to(&mut editor, "A", (0., -2.));
    move_to(&mut editor, "B", (0., 2.));
    assert!(editor.current().shape("P").is_none());
    assert!(editor.current().shape("T").is_none());
    assert!(editor.current().shape("U").is_none());
}

#[test]
fn collinear_closed_segments_have_a_root_only_at_a_unique_shared_endpoint() {
    let source = "\
        A=(0,0)\nB=(2,2)\nC=(5,5)\nD=(1,1)\nE=(6,6)\nF=(7,7)\nT=(2,5)\n\
        s=segment(A,B)\nsr=segment(B,A)\nq=segment(B,C)\nqr=segment(C,B)\n\
        overlap=segment(D,C)\ndisjoint=segment(E,F)\nl=line(B,T)\nwhole=line(A,C)\n\
        P=intersect(s,q)\nQ=intersect(q,s)\nR=intersect(sr,qr)\nS=intersect(qr,sr)\n\
        second=intersect(s,q,2)\nO=intersect(s,overlap)\nU=intersect(s,disjoint)\n\
        V=intersect(s,sr)\nW=intersect(s,whole)\n\
        X0=common(s,q,l)\nX1=common(s,l,q)\nX2=common(q,s,l)\nX3=common(q,l,s)\n\
        X4=common(l,s,q)\nX5=common(l,q,s)\nX6=common(sr,qr,overlap)\nX7=common(s,q,disjoint)";
    let mut editor = drawing(source);
    for name in ["P", "Q", "R", "S", "X0", "X1", "X2", "X3", "X4", "X5", "X6"] {
        assert_eq!(
            editor.current().shape(name),
            Some(Shape::Point((2., 2.))),
            "{name}"
        );
    }
    for name in ["second", "O", "U", "V", "W", "X7"] {
        assert_eq!(editor.current().shape(name), None, "{name}");
    }
    // With the same shared input endpoint but reversed vertical direction,
    // closed segment membership still returns the exact editable point B.
    for (name, point) in [("A", (2., 0.)), ("C", (2., 5.)), ("T", (3., 2.))] {
        move_to(&mut editor, name, point);
    }
    for name in ["P", "Q", "R", "S", "X0", "X1", "X2", "X3", "X4", "X5"] {
        assert_eq!(
            editor.current().shape(name),
            Some(Shape::Point((2., 2.))),
            "{name}"
        );
    }
}

#[test]
fn near_parallel_and_near_touching_segments_are_not_promoted_to_collinear_contacts() {
    let editor = drawing(
        "A=(0,0)\nB=(2,0)\ns=segment(A,B)\n\
        C=(2.000000001,0)\nD=(4,0)\nq=segment(C,D)\n\
        E=(0,0.000001)\nF=(2,0.0000010000001)\np=segment(E,F)\n\
        G=(0,-0.0000001)\nH=(2,0.0000001)\ncrossing=segment(G,H)\n\
        J=intersect(s,q)\nK=intersect(s,p)\nL=intersect(p,s)\nX=intersect(s,crossing)\nY=intersect(crossing,s)",
    );
    for name in ["J", "K", "L"] {
        assert_eq!(editor.current().shape(name), None, "{name}");
    }
    for name in ["X", "Y"] {
        check_point(&editor, name, (1., 0.));
    }
}

#[test]
fn exact_shared_endpoint_of_nearly_parallel_segments_needs_no_unstable_solve() {
    let editor = drawing(
        "A=(0,0)\nB=(1,0)\nC=(2,0.0000000000001)\nD=(2,0)\nE=(0,1)\n\
        s=segment(A,B)\nt=segment(A,C)\nr=segment(B,A)\nu=segment(C,A)\n\
        overlap=segment(A,D)\nl=line(A,E)\n\
        X=intersect(s,t)\nY=intersect(t,s)\nZ=intersect(r,u)\nT=common(s,t,l)\n\
        O=intersect(s,overlap)\nP=intersect(overlap,r)\nsecond=intersect(s,t,2)",
    );
    for name in ["X", "Y", "Z", "T"] {
        assert_eq!(
            editor.current().shape(name),
            Some(Shape::Point((0., 0.))),
            "{name}"
        );
    }
    for name in ["O", "P", "second"] {
        assert_eq!(editor.current().shape(name), None, "{name}");
    }
}
