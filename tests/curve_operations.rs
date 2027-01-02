use graphtype::{Editor, Scene, Shape};
use serde_json::json;
fn commit(e: &mut Editor, v: serde_json::Value) {
    e.edit(vec![serde_json::from_value(v).unwrap()], false, |_, _| {
        Ok(())
    })
    .unwrap();
}
fn point(e: &Editor, n: &str) -> (f64, f64) {
    match e.current().shape(n) {
        Some(Shape::Point(p)) => p,
        x => panic!("{n}: {x:?}"),
    }
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} != {b}")
}
#[test]
fn parameter_points_tangent_crossing_and_dependency_propagation() {
    let mut e = Editor::default();
    let source="O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\na=slider(1,0,2,0.25)\nf=function(x,a*x^2)\nc=plot(cs,f(x),-3,3)\nA=(0,1)\nB=(2,1)\nl=line(A,B)\nP=pointon(c,a)\nT=tangentat(c,1)\nI=curveintersect(c,l,0.8,0.5)\nX=xcoord(I)\nu=uparam(I)\nv=vparam(I)\ncut=trim(c,0,u)";
    commit(&mut e, json!({"op":"apply","source":source}));
    let p = point(&e, "P");
    near(p.0, 1.);
    near(p.1, 1.);
    let p = point(&e, "I");
    near(p.0, 1.);
    near(p.1, 1.);
    let [u, v, r] = e.current().curve_crossing("I").unwrap();
    near(u, 1.);
    near(v, 0.5);
    assert!(r < 1e-10);
    let Some(Shape::Line([a, b])) = e.current().shape("T") else {
        panic!("T")
    };
    near((b.1 - a.1) / (b.0 - a.0), 2.);
    commit(&mut e, json!({"op":"setSlider","name":"a","value":2}));
    near(point(&e, "P").1, 8.);
    near(point(&e, "I").0, 1. / 2f64.sqrt());
    let Shape::Scalar(u) = e.current().shape("u").unwrap() else {
        panic!()
    };
    near(u, 1. / 2f64.sqrt());
    near(e.current().curve_geometry("cut").unwrap().domain[1], u);
    assert_eq!(
        Scene::open(e.current().document().clone())
            .unwrap()
            .shape("I"),
        e.current().shape("I")
    );
}
#[test]
fn exact_trimming_and_locus() {
    let mut e = Editor::default();
    let s="A=(0,0)\nB=(0,4)\nC=(4,4)\nD=(4,0)\np=bezier(A,B,C,D)\nt=slider(0.5,0,1,0.05)\nP=pointon(p,t)\nq=trim(p,0.25,0.75)\nr=locus(P,t,0.25,0.75)\nM=midpoint(P,A)\ns=locus(M,t,0,1)";
    commit(&mut e, json!({"op":"apply","source":s}));
    let q = e.current().path_geometry("q").unwrap();
    let r = e.current().path_geometry("r").unwrap();
    assert_eq!(q, r);
    use kurbo::{ParamCurve, PathEl};
    assert!(matches!(
        q.elements(),
        [PathEl::MoveTo(_), PathEl::CurveTo(..)]
    ));
    let original = e.current().path_geometry("p").unwrap();
    let o = original.segments().next().unwrap();
    let v = q.segments().next().unwrap();
    for i in 0..=10 {
        let t = i as f64 / 10.;
        let p = v.eval(t);
        let q = o.eval(0.25 + 0.5 * t);
        near(p.x, q.x);
        near(p.y, q.y);
    }
    assert!(e.current().sampled_locus("s"));
    assert!(!e.current().sampled_locus("r"));
    let prior = e.current().path_geometry("s").unwrap();
    commit(&mut e, json!({"op":"move","name":"B","x":1,"y":5}));
    assert_ne!(e.current().path_geometry("s").unwrap(), prior);
}
#[test]
fn rejects_nonregular_and_unreliable_roots() {
    let mut e = Editor::default();
    let s="O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\nf=plot(cs,abs(x),-2,2)\ng=plot(cs,1/x,-2,2)\nA=(-2,0)\nB=(2,0)\nl=line(A,B)\nT=tangentat(f,0)\nI=curveintersect(g,l,-0.1,0.5)\nJ=curveintersect(f,f,1,1)\nP=pointon(g,0)";
    commit(&mut e, json!({"op":"apply","source":s}));
    for n in ["T", "I", "J", "P"] {
        assert!(e.current().shape(n).is_none(), "{n}")
    }
}

#[test]
fn implicit_and_conic_level_roots_and_tangents() {
    let mut e = Editor::default();
    let s="O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\nA=(-3,0)\nB=(3,0)\nl=segment(A,B)\nc=implicit(cs,x^2+y^2-1)\nK=levelintersect(l,c,0.5,1)\nT=leveltangent(K,c)\nd=ellipse(cs,0,0,2,1,0)\nJ=levelintersect(l,d,0.5,1)\nP=pointon(d,0)\nF=leveltangent(P,d)";
    commit(&mut e, json!({"op":"apply","source":s}));
    near(point(&e, "K").0, 1.);
    near(point(&e, "J").0, 2.);
    near(point(&e, "P").0, 2.);
    let Some(Shape::Line([a, b])) = e.current().shape("T") else {
        panic!("T")
    };
    near(a.0, b.0);
    let Some(Shape::Line([a, b])) = e.current().shape("F") else {
        panic!("F")
    };
    near(a.0, b.0);
}

#[test]
fn collapsed_trim_is_not_a_successful_drawing() {
    let mut e = Editor::default();
    commit(
        &mut e,
        json!({"op":"apply","source":"A=(9999,9999)\nB=(10000,10000)\nl=segment(A,B)\nr=trim(l,0,1e-20)"}),
    );
    assert!(e.current().shape("r").is_none());
}
