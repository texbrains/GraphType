use super::parser::formula_text;
use super::*;

fn parse(source: &str) -> Result<Vec<Declaration>, String> {
    compile(source).map(|program| program.decls)
}

fn move_point(source: &str, name: &str, x: f64, y: f64) -> Result<String, String> {
    let mut source = source.to_owned();
    let mut program = compile(&source)?;
    let index = program.decls.iter().position(|d| d.name == name).unwrap();
    super::move_point(
        &mut source,
        &mut program.locations,
        index,
        &mut program.decls[index],
        (x, y),
    )?;
    Ok(source)
}

#[test]
fn forward_references_and_collinear_points_keep_declaration_order() {
    let input =
        "t=triangle(A,B,C)\ni=incircle(A,B,C)\no=circumcircle(A,B,C)\nA=(0,0)\nB=(1,0)\nC=(2,0)";
    let rows = parse(input).unwrap();
    let points = ["A", "B", "C"].map(String::from);
    assert_eq!(rows[0].kind, Kind::Triangle(points.clone()));
    assert_eq!(rows[1].kind, Kind::Incircle(points.clone()));
    assert_eq!(rows[2].kind, Kind::Circumcircle(points));
    assert_eq!(rows[5].name, "C");
    assert!(parse("\n  # 空图稿\n").unwrap().is_empty());
}

#[test]
fn invalid_declarations_report_the_source_line() {
    for line in [
        "1p=(0,0)",
        "A=(0,0)",
        "X=(NaN,1)",
        "X=(0,1e999)",
        "X=(-10001,1)",
        "X=(1,2,3)",
        "X=(1,2) extra",
        "X=triangle(A,B,Q)",
        "X=triangle(A,B,X)",
        "X=incircle(A,B)",
        "X=midpoint(A,B,A)",
        "X=circle(A)",
        "X=segment(A,)",
        "X=other(A,A,B)",
    ] {
        let error = parse(&format!("A=(1,1)\n# 注释\nB=(0,0)\n{line}")).unwrap_err();
        assert!(error.contains("Line 4:"), "{error}");
    }
}

#[test]
fn constructions_can_share_chained_midpoints_in_any_order() {
    let source = "s=segment(N,B)\nc=circle(M,N)\nt=triangle(A,M,N)\nN=midpoint(M,B)\nM = midpoint( A, B ) # M\nA=(1,1)\nB=(3,3)";
    let rows = parse(source).unwrap();
    assert_eq!(rows[0].kind, Kind::Segment(["N", "B"].map(String::from)));
    assert_eq!(rows[1].kind, Kind::Circle(["M", "N"].map(String::from)));
    assert_eq!(rows[2].kind.references(), ["A", "M", "N"]);
    assert_eq!(rows[3].kind, Kind::Midpoint(["M", "B"].map(String::from)));
    assert!(move_point(source, "M", 5.0, 1.0).is_err());
    assert_eq!(rename(source,"M","K").unwrap(),
            "s=segment(N,B)\nc=circle(K,N)\nt=triangle(A,K,N)\nN=midpoint(K,B)\nK = midpoint( A, B ) # M\nA=(1,1)\nB=(3,3)");
}

#[test]
fn cycle_diagnostic_shows_only_the_cycle_and_the_closing_reference() {
    let input = "s=segment(A,M)\nA=(0,0)\nM=midpoint(A,N)\n# comment\nN=midpoint(M,A)";
    let error = parse(input).unwrap_err();
    assert!(
        error.contains("Line 5:") && error.contains("M -> N -> M"),
        "{error}"
    );
    assert!(parse("A=midpoint(A,A)").unwrap_err().contains("A -> A"));
    assert!(parse("A=(0,0)\ns=segment(A,A)\nM=midpoint(A,s)")
        .unwrap_err()
        .contains("Line 3:"));
}

#[test]
fn longest_point_chain_is_valid() {
    let mut input: String = (1..MAX_DECLARATIONS)
        .map(|i| format!("M{i}=midpoint(M{},M0)\n", i - 1))
        .rev()
        .collect();
    input.push_str("M0=(0,0)");
    let program = compile(&input).unwrap();
    assert_eq!(program.decls.len(), MAX_DECLARATIONS);
    assert_eq!(
        program.order,
        (0..MAX_DECLARATIONS).rev().collect::<Vec<_>>()
    );
}

#[test]
fn names_are_limited_on_declaration_and_rename() {
    let name = "a".repeat(64);
    let source = format!("{name}=(1,1)");
    assert!(parse(&source).is_ok());
    assert!(parse(&format!("b{source}")).is_err());
    assert!(rename(&source, &name, &format!("{name}_")).is_err());
}

#[test]
fn declaration_limit_counts_only_objects() {
    let source: String = (0..MAX_DECLARATIONS)
        .map(|i| format!("\nP{i}=(0,0)\n"))
        .collect();
    assert_eq!(parse(&source).unwrap().len(), MAX_DECLARATIONS);
    assert!(parse(&(source + &format!("P{MAX_DECLARATIONS}=(0,0)")))
        .unwrap_err()
        .contains(&MAX_DECLARATIONS.to_string()));
}

#[test]
fn capacity_budgets_are_independent_of_declaration_count() {
    let comment = format!("#{}", "x".repeat(MAX_SOURCE_BYTES));
    assert!(parse(&comment)
        .unwrap_err()
        .contains(&MAX_SOURCE_BYTES.to_string()));
    let rows = vec![r#"s,"x""#; MAX_LEGEND_ROWS].join(",");
    let valid = format!("A=(0,0)\nB=(1,1)\ns=segment(A,B)\nL=legend(A,{rows})");
    assert!(parse(&valid).is_ok());
    let too_many = format!("{},s,\"x\")", valid.trim_end_matches(')'));
    assert!(parse(&too_many)
        .unwrap_err()
        .contains(&MAX_LEGEND_ROWS.to_string()));
    let mut many = "A=(0,0)\nB=(1,1)\ns=segment(A,B)\n".to_owned();
    for i in 0..=(MAX_REFERENCES / MAX_LEGEND_ROWS) {
        many.push_str(&format!("L{i}=legend(A,{rows})\n"));
    }
    assert!(parse(&many)
        .unwrap_err()
        .contains(&MAX_REFERENCES.to_string()));
}

#[test]
fn moving_changes_only_the_affected_numeric_tokens() {
    let input = "# 点\r\n  _x1 = ( -1e4 , +2.0 ) # 位置\r\n";
    assert_eq!(
        move_point(input, "_x1", 10000.0, 2.0).unwrap(),
        "# 点\r\n  _x1 = ( 10000 , +2.0 ) # 位置\r\n"
    );
    assert!(move_point(input, "_x1", f64::INFINITY, 2.0).is_err());
}

#[test]
fn renaming_only_targets_the_declaration_and_references() {
    let input =
        "triangle = (0,0) # triangle\ntriangle2=(1,1)\nt = triangle(triangle, triangle2,triangle)";
    let expected = "P = (0,0) # triangle\ntriangle2=(1,1)\nt = triangle(P, triangle2,P)";
    assert_eq!(rename(input, "triangle", "P").unwrap(), expected);
    assert!(rename(input, "triangle", "t").is_err());
    assert!(rename(input, "t", "x y").is_err());
    assert!(move_point(input, "t", 0.0, 1.0).is_err());
}

#[test]
fn quoted_formulas_keep_delimiters_and_escape_sequences_during_rename() {
    let input = r#"f = formula(A, "\\vec{A}(x,y) + \"A#\"")  # A
A = (1, 2)"#;
    let renamed = rename(input, "A", "Origin").unwrap();
    assert_eq!(
        renamed,
        r#"f = formula(Origin, "\\vec{A}(x,y) + \"A#\"")  # A
Origin = (1, 2)"#
    );
    assert_eq!(
        parse(&renamed).unwrap()[0].kind,
        Kind::Formula {
            anchor: "Origin".into(),
            latex: r#"\vec{A}(x,y) + "A#""#.into()
        }
    );
}

#[test]
fn invalid_formula_inputs_are_diagnosed_at_the_declaration() {
    assert_eq!(formula_text(r#""\\{x\\}""#).unwrap(), r"\{x\}");
    for formula in [
        r#"formula(A, "\\frac{")"#,
        r#"formula(A, "a}")"#,
        &format!("formula(A, \"{}x{}\")", "{".repeat(33), "}".repeat(33)),
        r#"formula(A, "")"#,
        r#"formula(A, "  ")"#,
        r#"formula(A, "\frac{1}{2}")"#,
        r#"formula(A, "\vec{A}")"#,
        r#"formula(A, F)"#,
        r#"formula(A, "F", "G")"#,
        r#"formula(A, "F)"#,
        r#"formula(c, "F")"#,
        r#"formula(other, "F")"#,
        &format!("formula(A, \"{}\")", "a".repeat(1025)),
    ] {
        let source = format!("A=(0,0)\nc=circle(A,A)\nf={formula}");
        let error = parse(&source).unwrap_err();
        assert!(error.contains("Line 3:"), "{error}");
    }
}

#[test]
fn slider_parametric_polar_and_curve_label_dependencies_respect_local_scope() {
    let source="O=(0,0)\nP=(1,2)\ncs=coords(O,-5,5,-5,5,1,1)\na=slider(0.55,0.2,0.75,0.005)\nt=scalar(2)\ntheta=scalar(3)\nc=parametric(cs,a*cos(t)+theta,sin(t)+a,0,6.283185307179586)\nr=polar(cs,1+cos(theta)+t,0,6.283185307179586)\nf=plot(cs,t*x+theta,0,2)\nL=curvelabel(P,c)";
    let rows = parse(source).unwrap();
    let find_kind = |name: &str| &rows.iter().find(|d| d.name == name).unwrap().kind;
    assert_eq!(
        find_kind("a"),
        &Kind::Slider {
            value: 0.55,
            range: [0.2, 0.75],
            step: 0.005
        }
    );
    assert_eq!(find_kind("c").references(), ["cs", "a", "theta", "a"]);
    assert_eq!(find_kind("r").references(), ["cs", "t"]);
    assert_eq!(find_kind("f").references(), ["cs", "t", "theta"]);
    assert_eq!(find_kind("L").references(), ["P", "c"]);
    assert!(find_kind("c")
        .curve_latex("c_1")
        .unwrap()
        .contains(r"\mathrm{c\_1}:\quad x(t)="));
    assert!(find_kind("r")
        .curve_latex("r")
        .unwrap()
        .contains(r"r(\theta)="));
    assert!(find_kind("f")
        .curve_latex("f")
        .unwrap()
        .starts_with("f(x)="));
    assert!(find_kind("a").curve_latex("a").is_none());
    let renamed = rename(source, "theta", "q").unwrap();
    assert!(
        renamed.contains("a*cos(t)+q")
            && renamed.contains("cos(theta)+t")
            && renamed.contains("t*x+q")
    );
    let renamed = rename(source, "t", "q").unwrap();
    assert!(
        renamed.contains("a*cos(t)+theta")
            && renamed.contains("cos(theta)+q")
            && renamed.contains("q*x+theta")
    );
    let capture="O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\na=slider(1,0,2,0.1)\nc=parametric(cs,a*cos(t),sin(t),0,6)\nr=polar(cs,a+theta,0,6)";
    for local in ["t", "theta"] {
        let error = rename(capture, "a", local).unwrap_err();
        assert!(error.contains("capture"), "{error}");
    }
    for bad in [
        "a=slider(0,1,2,0.1)",
        "a=slider(1,0,2,0)",
        "a=slider(1,0,2,3)",
        "a=slider(1,2,0,0.1)",
        "a=slider(NaN,0,2,0.1)",
        "a=slider(1,-1e308,1e308,1)",
        "x=slider(1,0,2,0.1)",
        "a=scalar(x)",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    assert!(parse("A=(0,0)\na=scalar(1)\nL=curvelabel(A,a)").is_err());
    assert!(parse("A=(0,0)\ncs=coords(A,-1,1,-1,1,1,1)\nc=parametric(cs,x,t,0,1)").is_err());
}

#[test]
fn source_curve_and_slider_edits_preserve_the_other_tokens_and_reject_injection() {
    let source="# slider and curves\r\nO=(0,0)\r\ncs=coords(O,-5,5,-5,5,1,1)\r\na = slider( 0.5500 , 0.2 , 0.75 , .005 ) # keep a\r\nc=parametric(cs, a*cos(t) , sin(t) , 0.0 , +6 ) # formula\r\nr=polar(cs,1+cos(theta),0,6)\r\nf=plot(cs,a*x,0,2)\r\n";
    assert_eq!(set_slider(source, "a", 0.55).unwrap(), source);
    let changed = set_slider(source, "a", 0.552).unwrap();
    assert!(changed.contains("a = slider( 0.552 , 0.2 , 0.75 , .005 ) # keep a\r\n"));
    assert!(set_slider(source, "a", 0.8).is_err());
    assert!(set_slider(source, "a", f64::NAN).is_err());
    assert!(set_slider(source, "c", 0.5).is_err());
    let changed = set_curve(
        source,
        "c",
        &["a * cos(t)".into(), "2*sin(t)".into()],
        [0., 6.],
    )
    .unwrap();
    assert!(changed.contains("c=parametric(cs, a * cos(t) , 2*sin(t) , 0.0 , +6 ) # formula\r\n"));
    assert_eq!(
        set_curve(source, "c", &["a*cos(t)".into(), "sin(t)".into()], [0., 6.]).unwrap(),
        source
    );
    assert!(parse(&changed).is_ok());
    let changed = set_curve(source, "r", &["a\t+cos(theta)".into()], [1., 7.]).unwrap();
    assert!(changed.contains("r=polar(cs,a\t+cos(theta),1,7)"));
    let changed = set_curve(source, "f", &["a*x^2".into()], [-1., 3.]).unwrap();
    assert!(changed.contains("f=plot(cs,a*x^2,-1,3)"));
    for attack in [
        "t\nX=(0,0)",
        "t\r",
        "t\u{2029}x",
        "t\u{0001}",
        "t # comment",
        "t),a=(0,0",
    ] {
        assert!(
            set_curve(source, "c", &[attack.into(), "sin(t)".into()], [0., 6.]).is_err(),
            "{attack:?}"
        );
    }
    assert!(set_curve(source, "c", &["t".into()], [0., 6.]).is_err());
    assert!(set_curve(source, "r", &["theta".into()], [7., 1.]).is_err());
}

#[test]
fn geometry_getters_and_expression_points_share_typed_dependency_graph() {
    let source = "P=point(max(r,l),h+theta+px)\npx=xcoord(A)\npy=ycoord(P)\nr=radius(c)\nl=length(s)\nh=area(T)\ntheta=anglevalue(a)\nA=(0,0)\nB=(2,0)\nC=(0,3)\nc=circle(A,B)\ns=segment(A,B)\nT=triangle(A,B,C)\na=angle(B,A,C)\nq=scalar(py)";
    let program = compile(source).unwrap();
    let kind = |name: &str| &program.decls.iter().find(|d| d.name == name).unwrap().kind;
    assert_eq!(kind("P").references(), ["r", "l", "h", "theta", "px"]);
    assert!(kind("P").is_point());
    assert!(!matches!(kind("P"), Kind::Point(..)));
    assert!(program.locations[program.decls.iter().position(|d| d.name == "P").unwrap()].is_none());
    for (name, accessor, unit, target) in [
        ("r", GeometryAccessor::Radius, "world", "c"),
        ("l", GeometryAccessor::Length, "world", "s"),
        ("h", GeometryAccessor::Area, "world2", "T"),
        ("theta", GeometryAccessor::AngleValue, "rad", "a"),
        ("px", GeometryAccessor::XCoord, "world", "A"),
        ("py", GeometryAccessor::YCoord, "world", "P"),
    ] {
        assert_eq!(
            kind(name),
            &Kind::GeometryValue {
                accessor,
                target: target.into()
            }
        );
        assert!(kind(name).is_scalar());
        assert_eq!(accessor.unit(), unit);
        assert!(kind(target).numeric_queries().contains(&accessor.as_str()));
        assert_eq!(kind(name).numeric_queries(), &[] as &[&str]);
    }
    for bad in [
        "A=(0,0)\nr=radius(A)",
        "A=(0,0)\nl=length(A)",
        "A=(0,0)\nh=area(A)",
        "A=(0,0)\na=anglevalue(A)",
        "a=scalar(2)\ny=ycoord(a)",
        "A=(0,0)\nx=xcoord(A)",
        "A=(0,0)\npi=xcoord(A)",
        "A=(0,0)\ne=xcoord(A)",
        "A=(0,0)\nr=xcoord(A+1)",
        "A=(0,0)\nr=xcoord(A,A)",
        "A=(0,0)\nr=scalar(xcoord(A))",
        "A=(0,0)\nm=measure(A)\nq=scalar(m)",
        "A=(0,0)\nP=point(A,1)",
        "P=point(x,1)",
        "P=point(1)",
        "P=point(1,2,3)",
        "P=point(1,)",
        "P=point(q,0)\nq=xcoord(P)",
        "P=point(q,0)\nq=scalar(r)\nr=xcoord(P)",
        "P=point(0,0)\ncs=coords(P,-1,1,-1,1,1,1)",
    ] {
        assert!(compile(bad).is_err(), "{bad}");
    }
}

#[test]
fn geometry_getter_and_expression_edits_keep_lexical_references_and_comments() {
    let source="# geometry values\r\nA=(1,2)\r\nr=xcoord(A) # keep A\r\na = scalar( r + 1 ) # keep r\r\nP = point( a + r , max(a,r) ) # P\r\n";
    assert_eq!(set_scalar(source, "a", "r + 1").unwrap(), source);
    let scalar = set_scalar(source, "a", "r + 2").unwrap();
    assert!(scalar.contains("a = scalar( r + 2 ) # keep r\r\n"));
    assert!(compile(&scalar).is_ok());
    assert!(set_scalar(source, "r", "2").is_err());
    let point = set_expression_point(source, "P", &["a*r".into(), "max(a,r)".into()]).unwrap();
    assert!(point.contains("P = point( a*r , max(a,r) ) # P\r\n"));
    assert!(compile(&point).is_ok());
    assert!(set_expression_point(source, "A", &["0".into(), "0".into()]).is_err());
    assert!(set_expression_point(source, "P", &["a".into()]).is_err());
    for attack in [
        "r\nX=(0,0)",
        "r\r",
        "r\u{2029}",
        "r\u{0001}",
        "r # comment",
        "r),a=(0,0",
    ] {
        assert!(set_scalar(source, "a", attack).is_err(), "{attack:?}");
        assert!(
            set_expression_point(source, "P", &[attack.into(), "a".into()]).is_err(),
            "{attack:?}"
        );
    }
    assert!(rename(source, "r", "pi").is_err());
    let renamed = rename(source, "r", "length").unwrap();
    assert!(renamed.contains("length=xcoord(A) # keep A"));
    assert!(renamed.contains("a = scalar( length + 1 ) # keep r"));
    assert!(renamed.contains("P = point( a + length , max(a,length) ) # P"));
    assert!(compile(&renamed).is_ok());
    let map = std::collections::BTreeMap::from([
        ("A".into(), "A2".into()),
        ("r".into(), "r2".into()),
        ("a".into(), "a2".into()),
        ("P".into(), "P2".into()),
    ]);
    let copy = instantiate(source, &map, (0., 0.)).unwrap();
    assert!(copy.contains("r2=xcoord(A2) # keep A"));
    assert!(copy.contains("P2 = point( a2 + r2 , max(a2,r2) ) # P"));
    assert!(compile(&copy).is_ok());
    let scope =
        "A=(0,0)\ncs=coords(A,-2,2,-2,2,1,1)\nr=xcoord(A)\np=parametric(cs,r*cos(t),sin(t),0,1)";
    assert!(rename(scope, "r", "t").is_err());
}

#[test]
fn expression_points_charge_both_coordinates_against_document_node_budget() {
    let expression = "sin(".repeat(20) + "1" + &")".repeat(20);
    // 21 nodes per expression. Use a wider balanced tree within each expression's
    // local AST limit to exceed the document budget before declaration count.
    let mut expr = expression;
    for _ in 0..4 {
        expr = format!("({expr})+({expr})");
    }
    let count = crate::numeric::Expr::parse(&expr).unwrap().node_count();
    let limit = MAX_NUMERIC_NODES / (2 * count);
    let valid = (0..limit)
        .map(|i| format!("P{i}=point({expr},{expr})\n"))
        .collect::<String>();
    assert!(compile(&valid).is_ok());
    let error = compile(&(valid + &format!("P{limit}=point({expr},{expr})")))
        .err()
        .unwrap();
    assert!(error.contains(&MAX_NUMERIC_NODES.to_string()), "{error}");
}

#[test]
fn named_functions_are_typed_forward_references_with_lexical_local_scope() {
    let source="O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\np=parametric(cs,f(g(t)),t(t)+t,0,1)\nq=scalar(f(2)+a)\nP=point(q,f(q))\nf=function(x,a*x)\ng=function(x,x+1)\nt=function(x,x^2)\na=scalar(3)\nsin=scalar(4)\ns=scalar(sin+sin(0))";
    let program = compile(source).unwrap();
    let kind = |name: &str| &program.decls.iter().find(|d| d.name == name).unwrap().kind;
    assert_eq!(kind("p").references(), ["cs", "f", "g", "t"]);
    assert_eq!(
        (0..4)
            .map(|i| kind("p").reference_is_function(i))
            .collect::<Vec<_>>(),
        [false, true, true, true]
    );
    assert_eq!(kind("q").references(), ["f", "a"]);
    assert!(kind("q").reference_is_function(0));
    assert!(!kind("q").reference_is_function(1));
    assert_eq!(kind("P").references(), ["q", "f", "q"]);
    assert!(!kind("P").reference_is_function(0));
    assert!(kind("P").reference_is_function(1));
    assert_eq!(kind("f").references(), ["a"]);
    assert_eq!(kind("f").curve_latex("f").unwrap(), r"f(x)=a\cdot x");
    let renamed = rename(source, "t", "theta").unwrap();
    assert!(renamed.contains("theta(t)+t"));
    assert!(compile(&renamed).is_ok());
    for invalid in [
        "f=function(x)",
        "f=function(y,y)",
        "f=function(x,x,2)",
        "f=function(x,f(x))",
        "f=function(x,g(x))\ng=function(x,x)",
        "f=function(x,a)\na=scalar(f(1))",
        "f=function(x,x)\na=scalar(f)",
        "a=scalar(1)\nb=scalar(a(1))",
        "a=scalar(missing(1))",
        "a=scalar(if(0,missing(1),2))",
        "f=function(x,x)\na=scalar(f(1,2))",
        "f=function(x,x)\na=scalar(f+f(1))",
        "x=function(x,x)",
        "pi=function(x,x)",
        "e=function(x,x)",
        "sin=function(x,x)",
        "if=function(x,x)",
        "log=function(x,x)",
        "A=(0,0)\ncs=coords(A,-2,2,-2,2,1,1)\nf=plot(cs,x,0,1)\nb=scalar(f(1))",
        "A=(0,0)\nf=function(x,x)\nl=curvelabel(A,f)",
    ] {
        assert!(compile(invalid).is_err(), "{invalid}");
    }
    assert!(rename(source, "f", "sin").is_err());
    assert!(rename(source, "f", "x").is_err());
    // Bare scalar rename to a local parameter must remain prohibited even
    // when named calls are present, but a named call can take a local's name.
    let capture="O=(0,0)\ncs=coords(O,-2,2,-2,2,1,1)\na=scalar(2)\nf=function(x,x)\np=parametric(cs,f(t)+a,t,0,1)";
    assert!(rename(capture, "a", "t").is_err());
    assert!(compile(&rename(capture, "f", "t").unwrap()).is_ok());
}

#[test]
fn named_function_source_setter_and_remap_preserve_call_tokens_and_comments() {
    let source="# definitions\r\na=scalar(2)\r\nf = function( x , a*x ) # f\r\nP=point(f(a),f(f(a))) # f(a)\r\n";
    assert_eq!(set_function(source, "f", "a*x").unwrap(), source);
    let changed = set_function(source, "f", "a * x^2").unwrap();
    assert!(changed.contains("f = function( x , a * x^2 ) # f\r\n"));
    assert!(compile(&changed).is_ok());
    assert!(set_function(source, "a", "x").is_err());
    for attack in [
        "g(x)",
        "x\nX=(0,0)",
        "x\r",
        "x\u{2029}",
        "x # comment",
        "x),A=(0,0",
    ] {
        assert!(set_function(source, "f", attack).is_err(), "{attack:?}");
    }
    let renamed = rename(source, "f", "f2").unwrap();
    assert!(renamed.contains("f2 = function( x , a*x ) # f"));
    assert!(renamed.contains("P=point(f2(a),f2(f2(a))) # f(a)"));
    let renamed = rename(source, "a", "b").unwrap();
    assert!(renamed.contains("f = function( x , b*x ) # f"));
    assert!(renamed.contains("P=point(f(b),f(f(b))) # f(a)"));
    let map = std::collections::BTreeMap::from([
        ("a".into(), "a2".into()),
        ("f".into(), "f2".into()),
        ("P".into(), "P2".into()),
    ]);
    let remapped = instantiate(source, &map, (0., 0.)).unwrap();
    assert!(remapped.contains("f2 = function( x , a2*x ) # f"));
    assert!(remapped.contains("P2=point(f2(a2),f2(f2(a2))) # f(a)"));
    assert!(compile(&remapped).is_ok());
    assert!(compile(&set_scalar(source, "a", "f(1)").unwrap()).is_err()); // indirect cycle
}

#[test]
fn expanded_call_budget_counts_every_occurrence_and_all_branches() {
    let mut body = "x".to_owned();
    for _ in 0..8 {
        body = format!("({body})+({body})");
    }
    let definition = format!("f=function(x,{body})\n");
    let valid = definition.clone() + "a=scalar(f(1)+f(1)+f(1))";
    assert!(compile(&valid).is_ok());
    let invalid = definition.clone() + "a=scalar(if(0,f(1)+f(1)+f(1)+f(1)+f(1),2))";
    let error = compile(&invalid).err().unwrap();
    assert!(
        error.contains(&crate::numeric::MAX_EVAL_STEPS.to_string()),
        "{error}"
    );
    // Raw AST work is tiny here, but expanding closures across the document
    // consumes the same total-node budget as inline expressions.
    let mut document = definition;
    for i in 0..100 {
        document.push_str(&format!("a{i}=scalar(f(1)+f(1)+f(1))\n"));
    }
    let error = compile(&document).err().unwrap();
    assert!(error.contains(&MAX_NUMERIC_NODES.to_string()), "{error}");
}
