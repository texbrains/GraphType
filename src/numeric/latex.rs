//! Render only validated AST nodes, never interpolate untrusted TeX source.
use super::{Binary, Expr, Function, NodeKind};

pub(crate) fn latex_identifier(name: &str) -> String {
    if name == "theta" {
        return r"\theta".into();
    }
    if name.len() == 1 && name.as_bytes()[0].is_ascii_alphabetic() {
        return name.into();
    }
    let escaped: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_string()
            } else if ch == '_' {
                r"\_".into()
            } else {
                "?".into()
            }
        })
        .collect();
    format!(r"\mathrm{{{escaped}}}")
}

struct Latex {
    text: String,
    precedence: u8,
}

impl Latex {
    fn new(text: String, precedence: u8) -> Self {
        Self { text, precedence }
    }

    fn grouped(self, precedence: u8, equal: bool) -> String {
        if self.precedence < precedence || (equal && self.precedence == precedence) {
            format!(r"\left({}\right)", self.text)
        } else {
            self.text
        }
    }

    fn atom(text: String) -> Self {
        Self::new(text, 9)
    }
}

impl Expr {
    /// A faithful math expression composed entirely from validated tokens.
    pub fn latex(&self) -> String {
        self.latex_node(self.root).text
    }

    fn latex_node(&self, index: usize) -> Latex {
        let node = &self.nodes[index];
        match &node.kind {
            NodeKind::Number(value) => {
                let token = node
                    .literal
                    .as_ref()
                    .map(|span| &self.source()[span.clone()]);
                match token {
                    Some("pi") => Latex::atom(r"\pi".into()),
                    Some("e") => Latex::atom(r"\mathrm{e}".into()),
                    Some(text) => {
                        if let Some((mantissa, exponent)) = text.split_once(['e', 'E']) {
                            Latex::new(format!(r"{mantissa}\cdot10^{{{exponent}}}"), 5)
                        } else {
                            Latex::atom(text.into())
                        }
                    }
                    None => Latex::atom(value.to_string()),
                }
            }
            NodeKind::Variable(i) => Latex::atom(latex_identifier(&self.variables[*i].0)),
            NodeKind::Negate(child) => {
                Latex::new(format!("-{}", self.latex_node(*child).grouped(6, true)), 6)
            }
            NodeKind::Binary(Binary::Divide, a, b) => Latex::atom(format!(
                r"\frac{{{}}}{{{}}}",
                self.latex_node(*a).text,
                self.latex_node(*b).text
            )),
            NodeKind::Binary(Binary::Power, a, b) => Latex::new(
                format!(
                    "{}^{{{}}}",
                    self.latex_node(*a).grouped(7, true),
                    self.latex_node(*b).text
                ),
                7,
            ),
            NodeKind::Binary(op, a, b) => {
                let (symbol, precedence) = match op {
                    Binary::Add => ("+", 3),
                    Binary::Subtract => ("-", 3),
                    Binary::Multiply => (r"\cdot ", 5),
                    Binary::Less => ("<", 1),
                    Binary::LessEqual => (r"\le ", 1),
                    Binary::Greater => (">", 1),
                    Binary::GreaterEqual => (r"\ge ", 1),
                    Binary::Equal => ("=", 1),
                    Binary::NotEqual => (r"\ne ", 1),
                    _ => unreachable!("fraction and power handled"),
                };
                let rhs = self.latex_node(*b);
                let rhs =
                    if matches!(op, Binary::Add | Binary::Subtract) && rhs.text.starts_with('-') {
                        format!(r"\left({}\right)", rhs.text)
                    } else {
                        rhs.grouped(precedence, true)
                    };
                Latex::new(
                    format!(
                        "{}{symbol}{rhs}",
                        self.latex_node(*a).grouped(precedence, false)
                    ),
                    precedence,
                )
            }
            NodeKind::NamedCall(call, argument) => Latex::atom(format!(
                r"{}\left({}\right)",
                latex_identifier(&self.calls[*call].0),
                self.latex_node(*argument).text
            )),
            NodeKind::Call(function, args) => {
                let a = self.latex_node(args[0]).text;
                let text = match function {
                    Function::Sqrt => format!(r"\sqrt{{{a}}}"),
                    Function::Abs => format!(r"\left|{a}\right|"),
                    Function::Floor => format!(r"\left\lfloor {a}\right\rfloor"),
                    Function::Ceil => format!(r"\left\lceil {a}\right\rceil"),
                    _ => {
                        let name = match function {
                            Function::Sin => r"\sin",
                            Function::Cos => r"\cos",
                            Function::Tan => r"\tan",
                            Function::Asin => r"\arcsin",
                            Function::Acos => r"\arccos",
                            Function::Atan => r"\arctan",
                            Function::Exp => r"\exp",
                            Function::Ln => r"\ln",
                            Function::Log10 => r"\log_{10}",
                            Function::Min => r"\min",
                            Function::Max => r"\max",
                            Function::If => r"\operatorname{if}",
                            _ => unreachable!("delimited functions handled"),
                        };
                        let tail = args[1..]
                            .iter()
                            .map(|&n| format!(",{}", self.latex_node(n).text))
                            .collect::<String>();
                        format!(r"{name}\left({a}{tail}\right)")
                    }
                };
                Latex::atom(text)
            }
        }
    }
}
