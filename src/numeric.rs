//! Bounded, real-valued numerical expressions. The AST is independent of
//! drawing state; callers supply variable values and optionally a plot's x.
use crate::messages as msg;
use std::ops::Range;
use std::sync::Arc;

#[path = "numeric_interval.rs"]
mod interval;
pub use interval::Continuity;

const MAX_BYTES: usize = 16 * 1024;
const MAX_NODES: usize = 1024;
const MAX_DEPTH: usize = 64;
const MAX_EVAL_STEPS: usize = 2048;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvalError {
    UndefinedVariable(String),
    Domain,
    DivisionByZero,
    NonFinite,
    Budget,
}

impl EvalError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UndefinedVariable(_) => "undefined_variable",
            Self::Domain => "domain",
            Self::DivisionByZero => "division_by_zero",
            Self::NonFinite => "non_finite",
            Self::Budget => "budget",
        }
    }

    /// A localized category without dynamic variable details, for compact
    /// persistent warning records which retain only stable error codes.
    pub fn generic_message(code: &str) -> &'static str {
        match code {
            "undefined_variable" => msg::expr_undefined_generic(),
            "domain" => msg::expr_domain(),
            "division_by_zero" => msg::expr_division_zero(),
            "non_finite" => msg::expr_nonfinite(),
            "budget" => msg::expr_budget(),
            _ => msg::expr_evaluation_failed(),
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::UndefinedVariable(name) => msg::expr_undefined(name),
            Self::Domain => msg::expr_domain().into(),
            Self::DivisionByZero => msg::expr_division_zero().into(),
            Self::NonFinite => msg::expr_nonfinite().into(),
            Self::Budget => msg::expr_budget().into(),
        }
    }
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}
impl std::error::Error for EvalError {}

#[derive(Clone, Debug)]
pub struct Expr {
    nodes: Arc<[Node]>,
    root: usize,
    variables: Arc<[(String, Range<usize>)]>,
}

impl PartialEq for Expr {
    fn eq(&self, other: &Self) -> bool {
        // Byte spans are source editing metadata, not numerical meaning.
        // A locked declaration or retained render cache must not regard
        // whitespace-only changes as a different construction.
        self.root == other.root
            && (Arc::ptr_eq(&self.nodes, &other.nodes) || self.nodes == other.nodes)
            && (Arc::ptr_eq(&self.variables, &other.variables)
                || (self.variables.len() == other.variables.len()
                    && self
                        .variables
                        .iter()
                        .zip(other.variables.iter())
                        .all(|(a, b)| a.0 == b.0)))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Node {
    kind: NodeKind,
    depth: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum NodeKind {
    Number(f64),
    Variable(usize),
    Negate(usize),
    Binary(Binary, usize, usize),
    Call(Function, Vec<usize>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Binary {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
}

impl Binary {
    fn comparison(self) -> bool {
        matches!(
            self,
            Self::Less
                | Self::LessEqual
                | Self::Greater
                | Self::GreaterEqual
                | Self::Equal
                | Self::NotEqual
        )
    }

    fn binding(self) -> (u8, u8) {
        match self {
            Self::Add | Self::Subtract => (3, 4),
            Self::Multiply | Self::Divide => (5, 6),
            // Equal binding powers deliberately make exponentiation right-associative.
            Self::Power => (7, 7),
            _ => (1, 2),
        }
    }

    fn eval(self, a: f64, b: f64) -> Result<f64, EvalError> {
        Ok(match self {
            Self::Add => a + b,
            Self::Subtract => a - b,
            Self::Multiply => a * b,
            Self::Divide => {
                if b == 0. {
                    return Err(EvalError::DivisionByZero);
                }
                a / b
            }
            Self::Power => {
                if a == 0. && b < 0. {
                    return Err(EvalError::DivisionByZero);
                }
                if (a == 0. && b == 0.) || (a < 0. && b.fract() != 0.) {
                    return Err(EvalError::Domain);
                }
                a.powf(b)
            }
            Self::Less => f64::from(a < b),
            Self::LessEqual => f64::from(a <= b),
            Self::Greater => f64::from(a > b),
            Self::GreaterEqual => f64::from(a >= b),
            Self::Equal => f64::from(a == b),
            Self::NotEqual => f64::from(a != b),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Function {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sqrt,
    Exp,
    Ln,
    Log10,
    Abs,
    Floor,
    Ceil,
    Min,
    Max,
    If,
}

impl Function {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "sin" => Self::Sin,
            "cos" => Self::Cos,
            "tan" => Self::Tan,
            "asin" => Self::Asin,
            "acos" => Self::Acos,
            "atan" => Self::Atan,
            "sqrt" => Self::Sqrt,
            "exp" => Self::Exp,
            "ln" => Self::Ln,
            "log" | "log10" => Self::Log10,
            "abs" => Self::Abs,
            "floor" => Self::Floor,
            "ceil" => Self::Ceil,
            "min" => Self::Min,
            "max" => Self::Max,
            "if" => Self::If,
            _ => return None,
        })
    }

    fn arity(self) -> usize {
        match self {
            Self::Min | Self::Max => 2,
            Self::If => 3,
            _ => 1,
        }
    }

    fn unary(self, x: f64) -> Result<f64, EvalError> {
        Ok(match self {
            Self::Sin => x.sin(),
            Self::Cos => x.cos(),
            Self::Tan => {
                // f64 pi/2 has a nonzero computed cosine from rounding.
                // Treat a machine-resolution pole as outside the real domain.
                if x.cos().abs() <= f64::EPSILON {
                    return Err(EvalError::Domain);
                }
                x.tan()
            }
            Self::Asin if (-1. ..=1.).contains(&x) => x.asin(),
            Self::Acos if (-1. ..=1.).contains(&x) => x.acos(),
            Self::Atan => x.atan(),
            Self::Sqrt if x >= 0. => x.sqrt(),
            Self::Exp => x.exp(),
            Self::Ln if x > 0. => x.ln(),
            Self::Log10 if x > 0. => x.log10(),
            Self::Abs => x.abs(),
            Self::Floor => x.floor(),
            Self::Ceil => x.ceil(),
            Self::Asin | Self::Acos | Self::Sqrt | Self::Ln | Self::Log10 => {
                return Err(EvalError::Domain);
            }
            _ => unreachable!("compiled unary function"),
        })
    }
}

impl Expr {
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > MAX_BYTES {
            return Err(msg::expr_at(1, msg::expr_budget()));
        }
        let mut parser = Parser {
            text,
            pos: 0,
            peeked: None,
            nodes: Vec::new(),
            variables: Vec::new(),
        };
        let root = parser.expression(0, 0)?;
        let end = parser.peek()?;
        if end.kind != TokenKind::End {
            return Err(parser.error(end.start, msg::expr_trailing()));
        }
        Ok(Self {
            nodes: parser.nodes.into(),
            root,
            variables: parser.variables.into(),
        })
    }

    /// Every lexical variable occurrence, including duplicates. Spans are
    /// UTF-8 byte ranges into the exact expression input; constants/calls are
    /// not variables, and x is included even when used as a plot local.
    pub fn variables(&self) -> &[(String, Range<usize>)] {
        &self.variables
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn eval(
        &self,
        x: Option<f64>,
        resolve: impl Fn(&str) -> Option<f64>,
    ) -> Result<f64, EvalError> {
        let mut remaining = MAX_EVAL_STEPS;
        self.evaluate(self.root, x, &resolve, &mut remaining)
    }

    fn evaluate(
        &self,
        index: usize,
        x: Option<f64>,
        resolve: &impl Fn(&str) -> Option<f64>,
        remaining: &mut usize,
    ) -> Result<f64, EvalError> {
        *remaining = remaining.checked_sub(1).ok_or(EvalError::Budget)?;
        let value = match &self.nodes[index].kind {
            NodeKind::Number(value) => *value,
            NodeKind::Variable(i) => {
                let name = &self.variables[*i].0;
                (if name == "x" {
                    x.or_else(|| resolve(name))
                } else {
                    resolve(name)
                })
                .ok_or_else(|| EvalError::UndefinedVariable(name.clone()))?
            }
            NodeKind::Negate(child) => -self.evaluate(*child, x, resolve, remaining)?,
            NodeKind::Binary(op, a, b) => {
                let a = self.evaluate(*a, x, resolve, remaining)?;
                let b = self.evaluate(*b, x, resolve, remaining)?;
                op.eval(a, b)?
            }
            NodeKind::Call(forward, args) => {
                let a = self.evaluate(args[0], x, resolve, remaining)?;
                match forward {
                    // Do not evaluate the unused branch: its domain, variable
                    // errors and step cost must not affect the selected branch.
                    Function::If => {
                        let branch = if a != 0. { 1 } else { 2 };
                        self.evaluate(args[branch], x, resolve, remaining)?
                    }
                    Function::Min => a.min(self.evaluate(args[1], x, resolve, remaining)?),
                    Function::Max => a.max(self.evaluate(args[1], x, resolve, remaining)?),
                    _ => forward.unary(a)?,
                }
            }
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err(EvalError::NonFinite)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TokenKind {
    Number(f64),
    Identifier,
    Open,
    Close,
    Comma,
    Operator(Binary),
    End,
}

#[derive(Clone, Copy, Debug)]
struct Token {
    kind: TokenKind,
    start: usize,
    end: usize,
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
    peeked: Option<Token>,
    nodes: Vec<Node>,
    variables: Vec<(String, Range<usize>)>,
}

impl Parser<'_> {
    fn error(&self, index: usize, reason: impl std::fmt::Display) -> String {
        msg::expr_at(self.text[..index].chars().count() + 1, reason)
    }

    fn digits(&mut self) -> usize {
        let start = self.pos;
        while self
            .text
            .as_bytes()
            .get(self.pos)
            .is_some_and(u8::is_ascii_digit)
        {
            self.pos += 1;
        }
        self.pos - start
    }

    fn lex(&mut self) -> Result<Token, String> {
        while let Some(ch) = self.text[self.pos..].chars().next() {
            if !ch.is_whitespace() {
                break;
            }
            self.pos += ch.len_utf8();
        }
        let start = self.pos;
        let bytes = self.text.as_bytes();
        let Some(&first) = bytes.get(start) else {
            return Ok(Token {
                kind: TokenKind::End,
                start,
                end: start,
            });
        };
        let kind = if first.is_ascii_digit() || first == b'.' {
            let mut digits = self.digits();
            if bytes.get(self.pos) == Some(&b'.') {
                self.pos += 1;
                digits += self.digits();
            }
            if digits == 0 {
                return Err(self.error(start, msg::expr_number()));
            }
            if matches!(bytes.get(self.pos), Some(b'e' | b'E')) {
                self.pos += 1;
                if matches!(bytes.get(self.pos), Some(b'+' | b'-')) {
                    self.pos += 1;
                }
                if self.digits() == 0 {
                    return Err(self.error(start, msg::expr_number()));
                }
            }
            let value = self.text[start..self.pos]
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .ok_or_else(|| self.error(start, msg::expr_number()))?;
            TokenKind::Number(value)
        } else if first.is_ascii_alphabetic() || first == b'_' {
            self.pos += 1;
            while bytes
                .get(self.pos)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
            {
                self.pos += 1;
            }
            TokenKind::Identifier
        } else {
            self.pos += 1;
            match first {
                b'(' => TokenKind::Open,
                b')' => TokenKind::Close,
                b',' => TokenKind::Comma,
                b'+' => TokenKind::Operator(Binary::Add),
                b'-' => TokenKind::Operator(Binary::Subtract),
                b'*' => TokenKind::Operator(Binary::Multiply),
                b'/' => TokenKind::Operator(Binary::Divide),
                b'^' => TokenKind::Operator(Binary::Power),
                b'<' | b'>' | b'=' | b'!' => {
                    let equal = bytes.get(self.pos) == Some(&b'=');
                    if equal {
                        self.pos += 1;
                    }
                    let op = match (first, equal) {
                        (b'<', false) => Binary::Less,
                        (b'<', true) => Binary::LessEqual,
                        (b'>', false) => Binary::Greater,
                        (b'>', true) => Binary::GreaterEqual,
                        (b'=', true) => Binary::Equal,
                        (b'!', true) => Binary::NotEqual,
                        _ => {
                            return Err(
                                self.error(start, msg::expr_token(&self.text[start..self.pos]))
                            )
                        }
                    };
                    TokenKind::Operator(op)
                }
                _ => {
                    let ch = self.text[start..].chars().next().expect("nonempty token");
                    return Err(self.error(start, msg::expr_token(ch)));
                }
            }
        };
        Ok(Token {
            kind,
            start,
            end: self.pos,
        })
    }

    fn peek(&mut self) -> Result<Token, String> {
        if let Some(token) = self.peeked {
            Ok(token)
        } else {
            let token = self.lex()?;
            self.peeked = Some(token);
            Ok(token)
        }
    }

    fn take(&mut self) -> Result<Token, String> {
        let token = self.peek()?;
        self.peeked = None;
        Ok(token)
    }

    fn expect_close(&mut self) -> Result<(), String> {
        let close = self.take()?;
        if close.kind == TokenKind::Close {
            Ok(())
        } else {
            Err(self.error(close.start, msg::expr_expected(")")))
        }
    }

    fn push(&mut self, kind: NodeKind, at: usize) -> Result<usize, String> {
        let depth = 1 + match &kind {
            NodeKind::Number(_) | NodeKind::Variable(_) => 0,
            NodeKind::Negate(child) => self.nodes[*child].depth,
            NodeKind::Binary(_, a, b) => self.nodes[*a].depth.max(self.nodes[*b].depth),
            NodeKind::Call(_, args) => args.iter().map(|&i| self.nodes[i].depth).max().unwrap_or(0),
        };
        if depth > MAX_DEPTH || self.nodes.len() >= MAX_NODES {
            return Err(self.error(at, msg::expr_budget()));
        }
        let index = self.nodes.len();
        self.nodes.push(Node { kind, depth });
        Ok(index)
    }

    fn expression(&mut self, min_binding: u8, nesting: usize) -> Result<usize, String> {
        if nesting > MAX_DEPTH {
            return Err(self.error(self.pos, msg::expr_budget()));
        }
        let first = self.take()?;
        let mut lhs = match first.kind {
            TokenKind::Number(value) => self.push(NodeKind::Number(value), first.start)?,
            TokenKind::Identifier => {
                let name = &self.text[first.start..first.end];
                if self.peek()?.kind == TokenKind::Open {
                    let function = Function::parse(name)
                        .ok_or_else(|| self.error(first.start, msg::expr_function(name)))?;
                    self.take()?;
                    let mut args = Vec::new();
                    if self.peek()?.kind != TokenKind::Close {
                        loop {
                            if args.len() == function.arity() {
                                return Err(self
                                    .error(first.start, msg::expr_arity(name, function.arity())));
                            }
                            args.push(self.expression(0, nesting + 1)?);
                            if self.peek()?.kind != TokenKind::Comma {
                                break;
                            }
                            self.take()?;
                        }
                    }
                    self.expect_close()?;
                    if args.len() != function.arity() {
                        return Err(
                            self.error(first.start, msg::expr_arity(name, function.arity()))
                        );
                    }
                    self.push(NodeKind::Call(function, args), first.start)?
                } else if let Some(value) = match name {
                    "pi" => Some(std::f64::consts::PI),
                    "e" => Some(std::f64::consts::E),
                    _ => None,
                } {
                    self.push(NodeKind::Number(value), first.start)?
                } else {
                    let index = self.variables.len();
                    self.variables.push((name.into(), first.start..first.end));
                    self.push(NodeKind::Variable(index), first.start)?
                }
            }
            TokenKind::Operator(Binary::Add | Binary::Subtract) => {
                // Exponentiation binds more tightly than unary signs, but a
                // signed exponent is valid: -2^2 == -(2^2), 2^-3 == 1/8.
                let child = self.expression(6, nesting + 1)?;
                if first.kind == TokenKind::Operator(Binary::Subtract) {
                    self.push(NodeKind::Negate(child), first.start)?
                } else {
                    child
                }
            }
            TokenKind::Open => {
                let child = self.expression(0, nesting + 1)?;
                self.expect_close()?;
                child
            }
            _ => return Err(self.error(first.start, msg::expr_operand())),
        };
        loop {
            let token = self.peek()?;
            let TokenKind::Operator(op) = token.kind else {
                break;
            };
            let (left, right) = op.binding();
            if left < min_binding {
                break;
            }
            if op.comparison()
                && matches!(self.nodes[lhs].kind,NodeKind::Binary(previous,..) if previous.comparison())
            {
                return Err(self.error(token.start, msg::expr_comparison()));
            }
            self.take()?;
            let rhs = self.expression(right, nesting + 1)?;
            lhs = self.push(NodeKind::Binary(op, lhs, rhs), token.start)?;
        }
        Ok(lhs)
    }
}

#[cfg(test)]
mod tests {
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
}
