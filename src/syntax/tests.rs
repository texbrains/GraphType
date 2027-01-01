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
