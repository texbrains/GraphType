use super::*;
use std::cell::Cell;

fn calculate(text: &str) -> Result<f64, EvalError> {
    Expr::parse(text).unwrap().eval(None, |_| None)
}

fn near(text: &str, expected: f64) {
    let actual = calculate(text).unwrap();
    assert!(
        (actual - expected).abs() <= 1e-12,
        "{text}: {actual} != {expected}"
    );
}

#[test]
fn precedence_and_scientific_literals_follow_real_math() {
    for (text, expected) in [
        ("-2^2", -4.),
        ("(-2)^2", 4.),
        ("2^3^2", 512.),
        ("2^-3", 0.125),
        ("-2^-2", -0.25),
        ("1+2*3", 7.),
        ("(1+2)*3", 9.),
        ("3*-2", -6.),
        ("--3", 3.),
        ("+2^3", 8.),
        ("2/3/4", 1. / 6.),
        ("1e-3 + .5 + 2E+1", 20.501),
        ("2.+3", 5.),
    ] {
        near(text, expected);
    }
}

#[test]
fn lexical_references_preserve_duplicate_utf8_byte_spans_and_x_override() {
    let text = "\u{a0}x + alpha_2 + pi + e + x + alpha_2";
    let expr = Expr::parse(text).unwrap();
    let references: Vec<_> = expr
        .variables()
        .iter()
        .map(|(name, span)| {
            assert_eq!(name, &text[span.clone()]);
            (name.as_str(), span.start)
        })
        .collect();
    assert_eq!(
        references,
        [("x", 2), ("alpha_2", 6), ("x", 25), ("alpha_2", 29)]
    );
    assert_eq!(expr.variables().len(), 4);
    let resolve = |name: &str| match name {
        "x" => Some(5.),
        "alpha_2" => Some(3.),
        _ => panic!("constant was treated as a variable: {name}"),
    };
    let constants = std::f64::consts::PI + std::f64::consts::E;
    assert!((expr.eval(Some(2.), resolve).unwrap() - (10. + constants)).abs() < 1e-12);
    assert!((expr.eval(None, resolve).unwrap() - (16. + constants)).abs() < 1e-12);
    assert_eq!(Expr::parse("x+pi*a").unwrap().node_count(), 5);
}

#[test]
fn all_supported_functions_and_numeric_comparisons() {
    for (text, expected) in [
        ("sin(pi/2)", 1.),
        ("cos(pi)", -1.),
        ("tan(pi/4)", 1.),
        ("asin(1)", std::f64::consts::FRAC_PI_2),
        ("acos(0)", std::f64::consts::FRAC_PI_2),
        ("atan(1)", std::f64::consts::FRAC_PI_4),
        ("sqrt(9)", 3.),
        ("exp(ln(2))", 2.),
        ("ln(e)", 1.),
        ("log(100)", 2.),
        ("log10(1000)", 3.),
        ("abs(-4)", 4.),
        ("floor(-1.2)", -2.),
        ("ceil(-1.2)", -1.),
        ("min(3,2)", 2.),
        ("max(-3,-2)", -2.),
        ("2<3", 1.),
        ("2<=2", 1.),
        ("2>3", 0.),
        ("2>=2", 1.),
        ("3==3", 1.),
        ("3!=3", 0.),
        ("1+2*3==7", 1.),
    ] {
        near(text, expected);
    }
}

#[test]
fn conditional_is_lazy_in_domain_dependencies_and_budget() {
    let piece = Expr::parse("if(x<0,sqrt(-x),sqrt(x))").unwrap();
    assert_eq!(piece.eval(Some(-4.), |_| None), Ok(2.));
    assert_eq!(piece.eval(Some(9.), |_| None), Ok(3.));
    assert_eq!(calculate("if(0,1/0,2)"), Ok(2.));
    assert_eq!(calculate("if(-1,3,sqrt(-1))"), Ok(3.));
    assert_eq!(calculate("if(0,missing,2)"), Ok(2.));
    let calls = Cell::new(0);
    let branch = Expr::parse("if(x==0, missing, present+present)").unwrap();
    assert_eq!(
        branch.eval(Some(1.), |name| {
            assert_eq!(name, "present");
            calls.set(calls.get() + 1);
            Some(6.)
        }),
        Ok(12.)
    );
    assert_eq!(calls.get(), 2);
}

#[test]
fn typed_domain_division_overflow_and_undefined_errors() {
    for text in [
        "sqrt(-1)",
        "ln(0)",
        "log(-1)",
        "asin(-2)",
        "acos(2)",
        "(-2)^0.5",
        "0^0",
        "tan(pi/2)",
    ] {
        let error = calculate(text).unwrap_err();
        assert_eq!(error, EvalError::Domain, "{text}");
        assert_eq!(error.code(), "domain");
    }
    for text in ["1/0", "1/-0", "0^-1"] {
        assert_eq!(calculate(text), Err(EvalError::DivisionByZero), "{text}");
    }
    for text in ["1e308*1e308", "exp(1000)", "10^1000"] {
        assert_eq!(calculate(text), Err(EvalError::NonFinite), "{text}");
    }
    let expr = Expr::parse("x+a").unwrap();
    assert_eq!(
        expr.eval(Some(1.), |_| None),
        Err(EvalError::UndefinedVariable("a".into()))
    );
    assert_eq!(
        expr.eval(None, |_| None),
        Err(EvalError::UndefinedVariable("x".into()))
    );
    assert_eq!(
        expr.eval(Some(f64::INFINITY), |_| Some(1.)),
        Err(EvalError::NonFinite)
    );
    assert_eq!(
        expr.eval(Some(1.), |_| Some(f64::NAN)),
        Err(EvalError::NonFinite)
    );
    near("tan(pi/2+1e-12)*0", 0.);
    near("exp(-1000)", 0.);
}

#[test]
fn malformed_calls_numbers_and_tokens_are_diagnosed_at_character_positions() {
    for text in [
        "",
        "1e",
        ".",
        "1.2.3",
        "1e999",
        "2x",
        "2(3)",
        "1<2<3",
        "x=2",
        "unknown(2)",
        "sin()",
        "sin(1,2)",
        "max(1)",
        "min(1,2,3)",
        "if(1,2)",
        "if(1,2,3,4)",
        "1+",
        "(1",
        "1)",
        "sin(2,)",
        "sin 2",
        "ϑ",
    ] {
        let error = Expr::parse(text).unwrap_err();
        assert!(error.contains("character"), "{text}: {error}");
    }
    let error = Expr::parse("\u{a0}x + $").unwrap_err();
    assert!(error.contains("character 6"), "{error}");
    crate::messages::set_language("zh_CN").unwrap();
    assert!(Expr::parse("sqrt()").unwrap_err().contains("第"));
    assert!(EvalError::DivisionByZero.message().contains("除数"));
    assert!(EvalError::generic_message("domain").contains("定义域"));
    crate::messages::set_language("en").unwrap();
}

#[test]
fn malicious_lengths_nesting_left_chains_and_ast_nodes_are_bounded() {
    for text in [
        " ".repeat(MAX_BYTES + 1),
        format!(
            "{}1{}",
            "(".repeat(MAX_DEPTH + 10),
            ")".repeat(MAX_DEPTH + 10)
        ),
        format!("{}1", "-".repeat(MAX_DEPTH + 10)),
        format!("{}1", "1+".repeat(MAX_DEPTH + 10)),
    ] {
        let error = Expr::parse(&text).unwrap_err();
        assert!(error.contains("budget"), "{error}");
    }
    let mut balanced = "x".to_owned();
    for _ in 0..10 {
        balanced = format!("({balanced}+{balanced})");
    }
    assert!(balanced.len() < MAX_BYTES);
    assert!(Expr::parse(&balanced).unwrap_err().contains("budget"));
    let valid = Expr::parse("1+2").unwrap();
    let mut steps = 1;
    assert_eq!(
        valid.evaluate(valid.root, None, &|_| None, &mut steps),
        Err(EvalError::Budget)
    );
}

#[test]
fn local_parameters_and_exact_expression_source_are_independent_of_scalar_names() {
    let text = " t + theta + x + pi ";
    let expr = Expr::parse(text).unwrap();
    assert_eq!(expr.source(), text);
    let resolve = |name: &str| match name {
        "t" => Some(3.),
        "theta" => Some(4.),
        "x" => Some(5.),
        _ => None,
    };
    let pi = std::f64::consts::PI;
    assert!((expr.eval_local("t", 1., resolve).unwrap() - (10. + pi)).abs() < 1e-12);
    assert!((expr.eval_local("theta", 1., resolve).unwrap() - (9. + pi)).abs() < 1e-12);
    assert!((expr.eval(Some(1.), resolve).unwrap() - (8. + pi)).abs() < 1e-12);
    assert_eq!(expr, Expr::parse("t+theta+x+pi").unwrap());
    let (status, range) =
        Expr::parse("1/(t-a)")
            .unwrap()
            .enclosure_on_local("t", [0., 2.], |name| (name == "a").then_some(1.));
    assert_eq!(status, Continuity::Uncertain);
    assert!(range.is_none());
}

#[test]
fn generated_latex_retains_precedence_constants_and_safe_identifiers() {
    for (text, latex) in [
        ("-2^2", "-2^{2}"),
        ("(-2)^2", r"\left(-2\right)^{2}"),
        ("(a+b)*c", r"\left(a+b\right)\cdot c"),
        ("a-(b-c)", r"a-\left(b-c\right)"),
        ("x-(-2)", r"x-\left(-2\right)"),
        ("x+(-2)", r"x+\left(-2\right)"),
        ("x-(-x^2)", r"x-\left(-x^{2}\right)"),
        ("a/(b+c)", r"\frac{a}{b+c}"),
        ("(a^b)^c", r"\left(a^{b}\right)^{c}"),
        ("2e-3", r"2\cdot10^{-3}"),
        ("pi+e", r"\pi+\mathrm{e}"),
        (
            "sin(theta)+rate_2",
            r"\sin\left(\theta\right)+\mathrm{rate\_2}",
        ),
        (
            "if(t<=0,abs(t),sqrt(t))",
            r"\operatorname{if}\left(t\le 0,\left|t\right|,\sqrt{t}\right)",
        ),
        ("log(100)", r"\log_{10}\left(100\right)"),
    ] {
        assert_eq!(Expr::parse(text).unwrap().latex(), latex, "{text}");
    }
    let symbolic = Expr::parse("pi").unwrap();
    let literal = Expr::parse("3.141592653589793").unwrap();
    assert_eq!(symbolic, literal);
    assert_ne!(symbolic.latex(), literal.latex());
}
#[test]
fn tangent_nominal_poles_reject_only_the_represented_pole() {
    use std::f64::consts::FRAC_PI_2;
    let tan = Expr::parse("tan(x)").unwrap();
    for k in (-512..=512).chain([-1000000, 1000000, -1000000000, 1000000000]) {
        let pole = (2. * f64::from(k) + 1.) * FRAC_PI_2;
        assert_eq!(
            tan.eval(Some(pole), |_| None),
            Err(EvalError::Domain),
            "{pole}"
        );
        for x in [pole.next_down(), pole.next_up()] {
            let actual = tan.eval(Some(x), |_| None).unwrap();
            assert!(actual.is_finite(), "{x}");
            assert_eq!(actual, x.tan());
        }
    }
    for source in [
        "tan(pi/2+2*pi)",
        "tan((2*3+1)*pi/2)",
        "tan(-5*pi/2)",
        "tan(5*pi/2)/1e16",
        "0*tan(7*pi/2)",
    ] {
        assert_eq!(calculate(source), Err(EvalError::Domain), "{source}");
    }
    near("if(0,tan(7*pi/2),2)", 2.);
    for source in ["tan(1e100)", "tan(-1e100)", "tan(4503599627370496)"] {
        assert_eq!(calculate(source), Err(EvalError::Precision), "{source}");
    }
    assert!(calculate("tan(1e10)").unwrap().is_finite());
    assert!(calculate("sin(1e100)").unwrap().is_finite());
}

#[test]
fn named_call_occurrences_capture_and_eager_argument_semantics() {
    use std::{collections::BTreeMap, sync::Arc};
    assert!(Expr::parse("f(2)").is_err());
    for invalid in ["f()", "f(1,2)", "sin()", "min(1)", "f(1)g(2)"] {
        assert!(Expr::parse_with_calls(invalid).is_err(), "{invalid}");
    }
    let text = "f(g(x)+a)+f(2)+sin(x)";
    let expr = Expr::parse_with_calls(text).unwrap();
    let refs = expr
        .references(Some("x"))
        .map(|(name, span, is_call)| {
            assert_eq!(&text[span.clone()], name);
            (name, is_call)
        })
        .collect::<Vec<_>>();
    assert_eq!(refs, [("f", true), ("g", true), ("a", false), ("f", true)]);
    assert_eq!(
        expr.call_references()
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["f", "g", "f"]
    );
    assert_eq!(
        expr,
        Expr::parse_with_calls("f( g(x) + a ) + f( 2 ) + sin(x)").unwrap()
    );
    assert_ne!(
        expr,
        Expr::parse_with_calls("g(g(x)+a)+f(2)+sin(x)").unwrap()
    );
    let f = Arc::new(super::BoundFunction::new(
        Expr::parse("a*x").unwrap(),
        BTreeMap::from([("a".into(), 3.)]),
    ));
    let g = Arc::new(super::BoundFunction::new(
        Expr::parse("x+1").unwrap(),
        BTreeMap::new(),
    ));
    let resolver = |name: &str| match name {
        "f" => Some(f.clone()),
        "g" => Some(g.clone()),
        _ => None,
    };
    let scalar = |name: &str| (name == "a").then_some(10.);
    let actual = expr
        .eval_with_functions(Some(0.), scalar, resolver)
        .unwrap();
    assert_eq!(actual, 39.); // f(g(0)+10)+f(2)=33+6; f captures 3, not caller's 10.
    assert_eq!(
        expr.expanded_node_count(resolver),
        Some(expr.node_count() + 2 * f.node_count() + g.node_count())
    );
    assert_eq!(
        Expr::parse_with_calls("f(2)").unwrap().eval(None, |_| None),
        Err(EvalError::UndefinedFunction("f".into()))
    );
    let constant = Arc::new(super::BoundFunction::new(
        Expr::parse("2").unwrap(),
        BTreeMap::new(),
    ));
    let resolve_constant = |_: &str| Some(constant.clone());
    let eager = Expr::parse_with_calls("f(1/0)").unwrap();
    assert_eq!(
        eager.eval_with_functions(None, |_| None, resolve_constant),
        Err(EvalError::DivisionByZero)
    );
    assert_eq!(
        eager
            .enclosure_with_functions("x", [0., 1.], |_| None, resolve_constant)
            .0,
        super::Continuity::Undefined
    );
    let lazy = Expr::parse_with_calls("if(0,f(1/0),2)").unwrap();
    assert_eq!(
        lazy.eval_with_functions(None, |_| None, resolve_constant),
        Ok(2.)
    );
    assert_eq!(
        lazy.enclosure_with_functions("x", [0., 1.], |_| None, resolve_constant),
        (super::Continuity::Continuous, Some([2., 2.]))
    );
    assert_eq!(
        Expr::parse_with_calls("f_1(g(2))").unwrap().latex(),
        r"\mathrm{f\_1}\left(g\left(2\right)\right)"
    );
    // Public BoundFunction construction cannot bypass the no- named-body-calls rule.
    let recursive = Arc::new(super::BoundFunction::new(
        Expr::parse_with_calls("f(x)").unwrap(),
        BTreeMap::new(),
    ));
    let call = Expr::parse_with_calls("f(0)").unwrap();
    assert_eq!(
        call.eval_with_functions(None, |_| None, |_| Some(recursive.clone())),
        Err(EvalError::UndefinedFunction("f".into()))
    );
    assert_eq!(call.expanded_node_count(|_| Some(recursive.clone())), None);
}

#[test]
fn named_calls_share_runtime_budgets_and_conservative_interval_domains() {
    use super::{BoundFunction, Continuity, MAX_EVAL_STEPS};
    use std::{collections::BTreeMap, sync::Arc};
    let body = Expr::parse("1/(x-a)").unwrap();
    let pole = Arc::new(BoundFunction::new(
        body,
        BTreeMap::from([("a".into(), 0.123456789)]),
    ));
    let call = Expr::parse_with_calls("f(t)").unwrap();
    let functions = |_: &str| Some(pole.clone());
    assert_eq!(
        call.eval_local_with_functions("t", 0.123456789, |_| None, functions),
        Err(EvalError::DivisionByZero)
    );
    assert_eq!(
        call.enclosure_with_functions("t", [0., 1.], |_| None, functions)
            .0,
        Continuity::Uncertain
    );
    let (state, bounds) = call.enclosure_with_functions("t", [0.2, 1.], |_| None, functions);
    assert_eq!(state, Continuity::Continuous);
    let [lo, hi] = bounds.unwrap();
    for i in 0..=128 {
        let x = 0.2 + 0.8 * f64::from(i) / 128.;
        let v = call
            .eval_local_with_functions("t", x, |_| None, functions)
            .unwrap();
        assert!((lo..=hi).contains(&v));
    }
    // Construct a large but legal body (511 AST nodes) and repeat it five
    // times in a small caller. No call can reset the evaluation budget.
    let mut text = "x".to_owned();
    for _ in 0..8 {
        text = format!("({text})+({text})");
    }
    let body = Expr::parse(&text).unwrap();
    let large = Arc::new(BoundFunction::new(body, BTreeMap::new()));
    let resolve = |_: &str| Some(large.clone());
    let safe = Expr::parse_with_calls("f(x)+f(x)+f(x)").unwrap();
    assert!(safe.expanded_node_count(resolve).unwrap() < MAX_EVAL_STEPS);
    assert_eq!(
        safe.eval_with_functions(Some(1.), |_| None, resolve),
        Ok(768.)
    );
    let huge = Expr::parse_with_calls("f(x)+f(x)+f(x)+f(x)+f(x)").unwrap();
    assert_eq!(huge.expanded_node_count(resolve), None);
    assert_eq!(
        huge.eval_with_functions(Some(1.), |_| None, resolve),
        Err(EvalError::Budget)
    );
    assert_eq!(
        huge.enclosure_with_functions("x", [1., 2.], |_| None, resolve),
        (Continuity::Uncertain, None)
    );
}

#[test]
fn named_function_inherits_parameterized_trig_enclosure_and_exact_work_limit() {
    use super::{BoundFunction, Continuity, MAX_EVAL_STEPS};
    use std::{collections::BTreeMap, sync::Arc};
    let sin = Arc::new(BoundFunction::new(
        Expr::parse("sin(x)").unwrap(),
        BTreeMap::new(),
    ));
    let call = Expr::parse_with_calls("f(t)").unwrap();
    let range = [1.4, 1.7];
    let named = call.enclosure_with_functions("t", range, |_| None, |_| Some(sin.clone()));
    let inline = Expr::parse("sin(t)")
        .unwrap()
        .enclosure_on_local("t", range, |_| None);
    assert_eq!(named, inline);
    assert_eq!(named.0, Continuity::Continuous);
    assert!(named.1.unwrap()[0] > 0.98);

    let mut text = "x".to_owned();
    for _ in 0..8 {
        text = format!("({text})+({text})");
    }
    let body = Expr::parse(&text.replacen("(x)+(x)", "x", 1)).unwrap();
    assert_eq!(body.node_count(), 509);
    let binding = Arc::new(BoundFunction::new(body, BTreeMap::new()));
    let functions = |_: &str| Some(binding.clone());
    let exact = Expr::parse_with_calls("-(f(x)+f(x)+f(x)+f(x))").unwrap();
    assert_eq!(exact.expanded_node_count(functions), Some(MAX_EVAL_STEPS));
    assert_eq!(
        exact.eval_with_functions(Some(1.), |_| None, functions),
        Ok(-1020.)
    );
    assert_eq!(
        exact.enclosure_with_functions("x", [1., 1.], |_| None, functions),
        (Continuity::Continuous, Some([-1020., -1020.]))
    );
    let over = Expr::parse_with_calls("--(f(x)+f(x)+f(x)+f(x))").unwrap();
    assert_eq!(over.expanded_node_count(functions), None);
    assert_eq!(
        over.eval_with_functions(Some(1.), |_| None, functions),
        Err(EvalError::Budget)
    );
}

#[test]
fn interval_jets_bound_smooth_derivatives_and_reject_nonsmooth_neighborhoods() {
    for (text, r) in [
        ("x^3+sin(x)", [-0.4, 0.7]),
        ("sqrt(x)+ln(x)", [0.8, 1.8]),
        ("tan(x)", [0.1, 0.6]),
        ("exp(x)/(1+x^2)", [-0.1, 0.3]),
        ("x^(-2)", [-3., -2.]),
        ("abs(sin(x))", [0.2, 0.8]),
    ] {
        let e = Expr::parse_with_calls(text).unwrap();
        let [lo, hi] = e.derivative_range("x", r, |_| None, |_| None).unwrap();
        for j in 0..=64 {
            let x = (r[1] - r[0]).mul_add(j as f64 / 64., r[0]);
            let (_, d) = e.derivative("x", x, |_| None, |_| None).unwrap();
            assert!(lo <= d && d <= hi, "{text}: {d} not in [{lo},{hi}]");
        }
    }
    for (text, x) in [
        ("abs(sin(x))", std::f64::consts::PI),
        ("floor(x)", 0.),
        ("sqrt(x)", 0.),
        ("min(x,-x)", 0.),
    ] {
        let e = Expr::parse_with_calls(text).unwrap();
        assert!(
            e.derivative_range("x", [x - 1e-5, x + 1e-5], |_| None, |_| None)
                .is_none(),
            "{text}"
        );
    }
}
