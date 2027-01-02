//! Shared immutable AST and lexical occurrence spans.
use super::MAX_EVAL_STEPS;
use super::{Binary, Function};
use std::{collections::BTreeMap, ops::Range, sync::Arc};

#[derive(Clone, Debug)]
pub struct Expr {
    pub(super) nodes: Arc<[Node]>,
    pub(super) root: usize,
    pub(super) variables: Arc<[(String, Range<usize>)]>,
    pub(super) calls: Arc<[(String, Range<usize>)]>,
    pub(super) source: Arc<str>,
}

impl PartialEq for Expr {
    fn eq(&self, other: &Self) -> bool {
        // Byte spans are source editing metadata, not numerical meaning.
        // A locked declaration or retained render cache must not regard
        // whitespace-only changes as a different construction.
        fn same_names(a: &[(String, Range<usize>)], b: &[(String, Range<usize>)]) -> bool {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.0 == b.0)
        }
        self.root == other.root
            && (Arc::ptr_eq(&self.nodes, &other.nodes) || self.nodes == other.nodes)
            && (Arc::ptr_eq(&self.variables, &other.variables)
                || same_names(&self.variables, &other.variables))
            && (Arc::ptr_eq(&self.calls, &other.calls) || same_names(&self.calls, &other.calls))
    }
}

#[derive(Clone, Debug)]
pub(super) struct Node {
    pub(super) kind: NodeKind,
    pub(super) depth: usize,
    pub(super) literal: Option<Range<usize>>,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.depth == other.depth
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum NodeKind {
    Number(f64),
    Variable(usize),
    Negate(usize),
    Binary(Binary, usize, usize),
    Call(Function, Vec<usize>),
    NamedCall(usize, usize),
}

/// An immutable single-argument function body and its evaluated scalar
/// environment. Its value equality is the dependency/cache identity.
#[derive(Clone, Debug, PartialEq)]
pub struct BoundFunction {
    pub(super) expression: Expr,
    pub(super) captures: BTreeMap<String, f64>,
}

impl BoundFunction {
    pub fn new(expression: Expr, captures: BTreeMap<String, f64>) -> Self {
        Self {
            expression,
            captures,
        }
    }

    pub fn node_count(&self) -> usize {
        self.expression.node_count()
    }
}

impl Expr {
    /// Every lexical variable occurrence, including duplicates. Spans are
    /// UTF-8 byte ranges into the exact expression input; constants/calls are
    /// not variables, and x is included even when used as a plot local.
    pub fn variables(&self) -> &[(String, Range<usize>)] {
        &self.variables
    }

    /// Lexical occurrences of named calls, including duplicates and nested
    /// calls in arguments. This excludes built-in function names.
    pub fn call_references(&self) -> &[(String, Range<usize>)] {
        &self.calls
    }

    /// Typed occurrence order shared by the source dependency graph and
    /// token-preserving edits. Only bare variables can be local parameters.
    pub(crate) fn references<'a>(
        &'a self,
        local: Option<&'a str>,
    ) -> impl Iterator<Item = (&'a str, &'a Range<usize>, bool)> {
        let mut variables = self
            .variables
            .iter()
            .filter(move |(name, _)| Some(name.as_str()) != local)
            .peekable();
        let mut calls = self.calls.iter().peekable();
        std::iter::from_fn(move || match (variables.peek(), calls.peek()) {
            (Some(v), Some(c)) if c.1.start < v.1.start => {
                calls.next().map(|(n, s)| (n.as_str(), s, true))
            }
            (Some(_), _) => variables.next().map(|(n, s)| (n.as_str(), s, false)),
            (None, Some(_)) => calls.next().map(|(n, s)| (n.as_str(), s, true)),
            (None, None) => None,
        })
    }

    pub(crate) fn plane_references(&self) -> impl Iterator<Item = (&str, &Range<usize>, bool)> {
        self.references(None)
            .filter(|(name, _, call)| *call || !matches!(*name, "x" | "y"))
    }

    /// Worst-case work, including every lexical call occurrence and lazy
    /// branch. A validated function body cannot contain named calls.
    pub fn expanded_node_count(
        &self,
        function: impl Fn(&str) -> Option<Arc<BoundFunction>>,
    ) -> Option<usize> {
        self.expanded_cost(|name| {
            let binding = function(name)?;
            binding
                .expression
                .calls
                .is_empty()
                .then(|| binding.node_count())
        })
    }

    pub(crate) fn expanded_cost(&self, body_cost: impl Fn(&str) -> Option<usize>) -> Option<usize> {
        let mut cost = self.node_count();
        for (name, _) in self.calls.iter() {
            cost = cost.checked_add(body_cost(name)?)?;
            if cost > MAX_EVAL_STEPS {
                return None;
            }
        }
        (cost <= MAX_EVAL_STEPS).then_some(cost)
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}
