//! Shared immutable AST and lexical occurrence spans.
use super::{Binary, Function};
use std::{ops::Range, sync::Arc};

#[derive(Clone, Debug)]
pub struct Expr {
    pub(super) nodes: Arc<[Node]>,
    pub(super) root: usize,
    pub(super) variables: Arc<[(String, Range<usize>)]>,
    pub(super) source: Arc<str>,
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
}

impl Expr {
    /// Every lexical variable occurrence, including duplicates. Spans are
    /// UTF-8 byte ranges into the exact expression input; constants/calls are
    /// not variables, and x is included even when used as a plot local.
    pub fn variables(&self) -> &[(String, Range<usize>)] {
        &self.variables
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}
