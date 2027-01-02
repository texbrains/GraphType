use graphtype::{Edit, Editor, Scene, Shape};
use serde_json::{json, Value};
fn edit(v: Value) -> Edit {
    serde_json::from_value(v).unwrap()
}
fn commit(e: &mut Editor, v: Value) {
    e.edit(vec![edit(v)], false, |_, _| Ok(())).unwrap();
}
fn reject(e: &mut Editor, v: Value) {
    let before = e.current().document().clone();
    let revision = e.revision();
    assert!(
        e.edit(vec![edit(v.clone())], false, |_, _| Ok(())).is_err(),
        "{v}"
    );
    assert_eq!(e.current().document(), &before);
    assert_eq!(e.revision(), revision);
}
fn area(e: &Editor, n: &str) -> f64 {
    e.current()
        .region_geometry(n)
        .unwrap()
        .area_estimate()
        .unwrap()
}
fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} != {b}");
}
const BOXES:&str="A=(0,0)\nB=(4,0)\nC=(4,4)\nD=(0,4)\nE=(2,2)\nF=(6,2)\nG=(6,6)\nH=(2,6)\np=polygon(A,B,C,D)\nq=polygon(E,F,G,H)\nu=union(p,q)\ni=intersection(p,q)\nd=difference(p,q)\nxr=xor(p,q)\ncl=clip(p,q)\nempty=difference(p,p)";

#[test]
fn boolean_areas_and_path_dependency_recompute() {
    let mut e = Editor::default();
    commit(&mut e, json!({"op":"apply","source":BOXES}));
    for (name, expected) in [
        ("u", 28.),
        ("i", 4.),
        ("d", 12.),
        ("xr", 24.),
        ("cl", 4.),
        ("empty", 0.),
    ] {
        near(area(&e, name), expected, 1e-7);
    }
    assert_eq!(
        e.current().region_geometry("xr").unwrap().components.len(),
        2
    );
    assert_eq!(e.current().shape("empty"), Some(Shape::Region));
    let before = e.current().document().clone();
    let orig = area(&e, "u");
    commit(&mut e, json!({"op":"move","name":"B","x":3,"y":0}));
    assert_ne!(area(&e, "u"), orig, "path dependency did not propagate");
    e.undo().unwrap();
    near(area(&e, "u"), orig, 1e-12);
    assert_eq!(e.current().document(), &before);
    commit(
        &mut e,
        json!({"op":"setRegion","name":"u","definition":"intersection(p,q)"}),
    );
    near(area(&e, "u"), 4., 1e-7);
    assert_eq!(
        e.current().document().objects["u"].id,
        before.objects["u"].id
    );
    reject(
        &mut e,
        json!({"op":"setPath","name":"p","definition":"polyline(A,B,C,D)"}),
    );
    reject(
        &mut e,
        json!({"op":"setRegion","name":"u","definition":"union(p,Missing)"}),
    );
    reject(
        &mut e,
        json!({"op":"setRegion","name":"u","definition":"union(p,u)"}),
    );
    reject(
        &mut e,
        json!({"op":"setRegion","name":"u","definition":"clip(p,q,u)"}),
    );
    let reopened = Scene::open(e.current().document().clone()).unwrap();
    assert_eq!(
        reopened.region_geometry("u"),
        e.current().region_geometry("u")
    );
}
#[test]
fn holes_disjoint_components_and_bezier_approximation() {
    let mut e = Editor::default();
    let s="O=(0,0)\nA=(4,0)\nB=(2,0)\nc=circle(O,A)\nd=circle(O,B)\nr=region(c,d)\nP=(0,0)\nQ=(0,4)\nS=(4,4)\nT=(4,0)\np=path(P,cubic(Q,S,T),close)\nv=region(p)";
    commit(&mut e, json!({"op":"apply","source":s}));
    let r = e.current().region_geometry("r").unwrap();
    assert_eq!((r.components.len(), r.holes()), (1, 1));
    near(
        r.area_estimate().unwrap(),
        12. * std::f64::consts::PI,
        0.002,
    );
    let v = e.current().region_geometry("v").unwrap();
    near(v.area_estimate().unwrap(), 9.6, 0.002);
    assert!(v.resolution > 0. && v.resolution < 0.001);
}
#[test]
fn inequalities_respect_domain_and_strict_zero() {
    let mut e = Editor::default();
    let s="O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\na=slider(1,0,2,0.25)\nf=function(x,x^2)\nr=inequality(cs,f(x)+f(y)-a,le)\nfull=inequality(cs,0,le)\nempty=inequality(cs,0,lt)\nhalf=inequality(cs,x,ge)\npole=inequality(cs,1/x,lt)\nderived=difference(full,pole)";
    commit(&mut e, json!({"op":"apply","source":s}));
    near(area(&e, "r"), std::f64::consts::PI, 0.001);
    near(area(&e, "full"), 64., 1e-8);
    near(area(&e, "empty"), 0., 1e-8);
    near(area(&e, "half"), 32., 1e-8);
    let pole = e.current().region_geometry("pole").unwrap();
    assert!(pole.unresolved_cells > 0 && pole.publishable());
    let derived = e.current().region_geometry("derived").unwrap();
    assert!(derived.incomplete_operands && !derived.publishable());
    assert!(pole
        .components
        .iter()
        .flatten()
        .flatten()
        .all(|p| p.0 <= 0.));
    commit(&mut e, json!({"op":"setSlider","name":"a","value":2}));
    near(area(&e, "r"), 2. * std::f64::consts::PI, 0.002);
    commit(
        &mut e,
        json!({"op":"setRegion","name":"r","definition":"inequality(cs,sin(100000*x)*sin(100000*y),le)"}),
    );
    assert_eq!(e.current().shape("r"), None);
    assert!(e
        .current()
        .geometry_diagnostics()
        .iter()
        .any(|(_, _, code)| *code == "region_budget"));
    e.undo().unwrap();
    assert!(e.current().region_geometry("r").is_some());
    reject(
        &mut e,
        json!({"op":"setRegion","name":"r","definition":"inequality(cs,x^2,eq)"}),
    );
}
