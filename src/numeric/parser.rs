//! Bounded lexical and Pratt parsing, preserving reference spans.
use super::{Binary, Expr, Function, Node, NodeKind, MAX_BYTES, MAX_DEPTH, MAX_NODES};
use crate::messages as msg;
use std::ops::Range;

impl Expr {
    pub fn parse(text: &str) -> Result<Self, String> {
        Self::parse_mode(text, false)
    }

    /// Parse a caller expression. The surrounding document must resolve and
    /// type-check all named calls before storing it.
    pub fn parse_with_calls(text: &str) -> Result<Self, String> {
        Self::parse_mode(text, true)
    }

    pub(crate) fn builtin_name(name: &str) -> bool {
        Function::parse(name).is_some()
    }

    fn parse_mode(text: &str, allow_calls: bool) -> Result<Self, String> {
        if text.len() > MAX_BYTES {
            return Err(msg::expr_at(1, msg::expr_budget()));
        }
        let mut parser = Parser {
            text,
            pos: 0,
            peeked: None,
            nodes: Vec::new(),
            variables: Vec::new(),
            calls: Vec::new(),
            allow_calls,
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
            calls: parser.calls.into(),
            source: text.into(),
        })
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
    calls: Vec<(String, Range<usize>)>,
    allow_calls: bool,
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
            NodeKind::Negate(child) | NodeKind::NamedCall(_, child) => self.nodes[*child].depth,
            NodeKind::Binary(_, a, b) => self.nodes[*a].depth.max(self.nodes[*b].depth),
            NodeKind::Call(_, args) => args.iter().map(|&i| self.nodes[i].depth).max().unwrap_or(0),
        };
        if depth > MAX_DEPTH || self.nodes.len() >= MAX_NODES {
            return Err(self.error(at, msg::expr_budget()));
        }
        let index = self.nodes.len();
        self.nodes.push(Node {
            kind,
            depth,
            literal: None,
        });
        Ok(index)
    }

    fn number(&mut self, value: f64, token: Token) -> Result<usize, String> {
        let index = self.push(NodeKind::Number(value), token.start)?;
        self.nodes[index].literal = Some(token.start..token.end);
        Ok(index)
    }

    fn expression(&mut self, min_binding: u8, nesting: usize) -> Result<usize, String> {
        if nesting > MAX_DEPTH {
            return Err(self.error(self.pos, msg::expr_budget()));
        }
        let first = self.take()?;
        let mut lhs = match first.kind {
            TokenKind::Number(value) => self.number(value, first)?,
            TokenKind::Identifier => {
                let name = &self.text[first.start..first.end];
                if self.peek()?.kind == TokenKind::Open {
                    let function = Function::parse(name);
                    if function.is_none() && !self.allow_calls {
                        return Err(self.error(first.start, msg::expr_function(name)));
                    }
                    let call_ref = if function.is_none() {
                        let index = self.calls.len();
                        self.calls.push((name.into(), first.start..first.end));
                        Some(index)
                    } else {
                        None
                    };
                    let arity = function.map_or(1, Function::arity);
                    self.take()?;
                    let mut args = Vec::new();
                    if self.peek()?.kind != TokenKind::Close {
                        loop {
                            if args.len() == arity {
                                return Err(self.error(first.start, msg::expr_arity(name, arity)));
                            }
                            args.push(self.expression(0, nesting + 1)?);
                            if self.peek()?.kind != TokenKind::Comma {
                                break;
                            }
                            self.take()?;
                        }
                    }
                    self.expect_close()?;
                    if args.len() != arity {
                        return Err(self.error(first.start, msg::expr_arity(name, arity)));
                    }
                    if let Some(function) = function {
                        self.push(NodeKind::Call(function, args), first.start)?
                    } else {
                        self.push(
                            NodeKind::NamedCall(call_ref.expect("named call reference"), args[0]),
                            first.start,
                        )?
                    }
                } else if let Some(value) = match name {
                    "pi" => Some(std::f64::consts::PI),
                    "e" => Some(std::f64::consts::E),
                    _ => None,
                } {
                    self.number(value, first)?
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
