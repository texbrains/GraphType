use graphtype::{DisplayList, Editor, Scene, Shape};
use serde_json::json;

fn scene(source: &str) -> Editor {
    let mut e = Editor::default();
    e.edit(
        vec![serde_json::from_value(json!({"op":"apply","source":source})).unwrap()],
        false,
        |_, _| Ok(()),
    )
    .unwrap();
    e
}
fn edit(e: &mut Editor, command: serde_json::Value) {
    e.edit(
        vec![serde_json::from_value(command).unwrap()],
        false,
        |_, _| Ok(()),
    )
    .unwrap();
}
fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} != {b}");
}

#[test]
fn translated_rotated_and_scaled_crossings_preserve_root_or_reject_tangency() {
    for (ox, oy, k) in [
        (0., 0., 1.),
        (8192., 8192., 1.),
        (-123., 45., 0.25),
        (5., -4., 8.),
    ] {
        for rotated in [false, true] {
            for (expression, baseline, exists) in
                [("x^2+1", 1., false), ("x^2", 0., false), ("x^2", 1., true)]
            {
                let map = |x: f64, y: f64| {
                    if rotated {
                        (ox - k * y, oy + k * x)
                    } else {
                        (ox + k * x, oy + k * y)
                    }
                };
                let (ax, ay) = map(-2., baseline);
                let (bx, by) = map(2., baseline);
                let expr = if rotated {
                    format!("parametric(cs,-({}),t,-2,2)", expression.replace("x", "t"))
                } else {
                    format!("plot(cs,{expression},-2,2)")
                };
                let source=format!("O=({ox},{oy})\ncs=coords(O,-5,5,-5,5,{k},{k})\nf={expr}\nA=({ax},{ay})\nB=({bx},{by})\nl=segment(A,B)\nI=curveintersect(f,l,0.8,0.7)\nU=uparam(I)\nP=midpoint(I,O)");
                let e = scene(&source);
                if exists {
                    let Some(Shape::Point(p)) = e.current().shape("I") else {
                        panic!("{source}")
                    };
                    let expected = map(1., 1.);
                    near(p.0, expected.0, 1e-8);
                    near(p.1, expected.1, 1e-8);
                    near(e.current().curve_crossing("I").unwrap()[0], 1., 1e-8);
                } else {
                    for n in ["I", "U", "P"] {
                        assert_eq!(e.current().shape(n), None, "{source}")
                    }
                }
            }
        }
    }
    let e=scene("O=(0,0)\ncs=coords(O,-5,5,-5,5,1,1)\nf=plot(cs,1e8*x^2+1e-14,-0.001,0.001)\nA=(-2,0)\nB=(2,0)\nl=segment(A,B)\nI=curveintersect(f,l,0.0001,0.5)");
    assert!(e.current().shape("I").is_none());
}

#[test]
fn inequality_equivalent_expressions_coordinate_swap_scale_and_translation() {
    for (ox, oy, k) in [(0., 0., 1.), (8192., 8192., 1.), (-7., 5., 2.)] {
        let source=format!("O=({ox},{oy})\ncs=coords(O,-4,4,-4,4,{k},{k})\n            band=inequality(cs,x^2-0.03125^2,le)\n            band2=inequality(cs,abs(x)-0.03125,le)\n            band3=inequality(cs,y^2-0.03125^2,le)\n            diag=inequality(cs,x^2-y^2,le)\n            diag2=inequality(cs,(x-y)*(x+y),le)\n            diag3=inequality(cs,y^2-x^2,le)\n            strip=inequality(cs,x^2-2,le)\n            strip2=inequality(cs,y^2-2,le)");
        let e = scene(&source);
        for (n, area, components) in [
            ("band", 0.5, 1),
            ("band2", 0.5, 1),
            ("band3", 0.5, 1),
            ("diag", 32., 2),
            ("diag2", 32., 2),
            ("diag3", 32., 2),
            ("strip", 16. * 2f64.sqrt(), 1),
            ("strip2", 16. * 2f64.sqrt(), 1),
        ] {
            let r = e
                .current()
                .region_geometry(n)
                .unwrap_or_else(|| panic!("{n}: {source}"));
            near(r.area_estimate().unwrap(), area * k * k, 1e-5 * k * k);
            assert_eq!(r.components.len(), components, "{n}");
            assert_eq!(r.unresolved_cells, 0, "{n}");
            assert!(r.publishable(), "{n}");
        }
    }
}

#[test]
fn path_tangent_seams_trim_ends_and_non_smooth_expressions() {
    let e=scene("A=(0,0)\nB=(2,0)\nC=(2,2)\nD=(0,2)\np=path(A,line(B),line(C),line(D),close)\n        T0=tangentat(p,0)\nT1=tangentat(p,1)\nT4=tangentat(p,4)\nq=trim(p,1,2)\nS=tangentat(q,1)\nU=tangentat(q,2)\n        cs=coords(A,-5,5,-5,5,1,1)\nf=plot(cs,abs(sin(x)),-5,5)\nT=tangentat(f,pi)\nR=tangentat(f,pi+0.01)\n        g=implicit(cs,abs(x)+y)\nX=leveltangent(A,g)\nh=implicit(cs,(1e12*x+1)^2+1)\nY=leveltangent(A,h)\n        c=parametric(cs,t^2,t^3,-1,1)\nZ=tangentat(c,0)");
    for n in ["T0", "T1", "T4", "T", "X", "Y", "Z"] {
        assert!(e.current().shape(n).is_none(), "{n}");
    }
    for n in ["S", "U"] {
        let Some(Shape::Line([a, b])) = e.current().shape(n) else {
            panic!("{n}")
        };
        near(a.0, b.0, 1e-10);
    }
    assert!(e.current().shape("R").is_some());
}

#[test]
fn locus_screens_intervals_and_varying_scalar_dependencies() {
    for expr in ["0.01/(a-0.3)", "floor(a-0.3)", "1/b"] {
        let source =
            format!("a=slider(0,0,1,0.01)\nb=scalar(a-0.3)\nP=point(a,{expr})\nL=locus(P,a,0,1)");
        let e = scene(&source);
        assert!(e.current().shape("L").is_none(), "{expr}");
    }
    let mut e = scene("a=slider(0,0,1,0.01)\nb=scalar(a^2+1)\nP=point(a,b)\nL=locus(P,a,0,1)");
    let p = e.current().path_geometry("L").unwrap();
    edit(&mut e, json!({"op":"setSlider","name":"a","value":0.5}));
    assert_eq!(e.current().path_geometry("L").unwrap(), p);
    e.undo().unwrap();
    let opened = Scene::open(e.current().document().clone()).unwrap();
    assert_eq!(opened.path_geometry("L").unwrap(), p);
}

#[test]
fn region_fill_none_is_distinct_from_default_and_survives_reopen_and_undo() {
    let mut e = scene("O=(0,0)\nA=(2,0)\nc=circle(O,A)\nr=region(c)");
    let initial = DisplayList::build(e.current(), None).unwrap().svg();
    assert!(initial.contains("#d9e6fb"));
    edit(&mut e, json!({"op":"style","name":"r","fill":"#ff0000"}));
    edit(&mut e, json!({"op":"style","name":"r","fill":"none"}));
    let doc = e.current().document().clone();
    assert_eq!(doc.objects["r"].style.fill.as_deref(), Some("none"));
    let saved = Scene::open(doc).unwrap();
    let svg = DisplayList::build(&saved, None).unwrap().svg();
    assert!(!svg.contains("#d9e6fb") && !svg.contains("#ff0000"));
    e.undo().unwrap();
    assert_eq!(
        e.current().document().objects["r"].style.fill.as_deref(),
        Some("#ff0000")
    );
    e.undo().unwrap();
    assert_eq!(e.current().document().objects["r"].style.fill, None);
}

#[test]
fn a_small_unresolved_strip_cannot_be_exported_as_diamonds() {
    for variable in ["x", "y"] {
        let e=scene(&format!("O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\nr=inequality(cs,min(abs({variable})-0.03125,abs({variable}-0.102)-0.001),le)"));
        if let Some(r) = e.current().region_geometry("r") {
            // If refinement cannot resolve the strip then the publication
            // must fail even though the omitted part of the domain is small.
            assert!(
                !r.publishable()
                    || ((r.area_estimate().unwrap() - 0.516).abs() < 1e-4
                        && r.components.len() == 2),
                "{variable}: {:?}",
                r
            );
        }
        let page = DisplayList::build(e.current(), None).unwrap();
        if let Some(r) = e.current().region_geometry("r") {
            if !r.publishable() {
                assert!(page.export(graphtype::Format::Svg).is_err());
            }
        } else {
            assert!(page.export(graphtype::Format::Svg).is_err());
        }
    }
}
