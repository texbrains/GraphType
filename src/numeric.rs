//! Bounded, real-valued numerical expressions. The AST is independent of
//! drawing state; callers supply variable values and optionally a plot's x.

mod ast;
mod eval;
mod functions;
mod interval;
mod parser;

pub use ast::Expr;
use ast::{Node, NodeKind};
pub use eval::EvalError;
use functions::{Binary, Function};
pub use interval::Continuity;

const MAX_BYTES: usize = 16 * 1024;
const MAX_NODES: usize = 1024;
const MAX_DEPTH: usize = 64;
const MAX_EVAL_STEPS: usize = 2048;

#[cfg(test)]
mod tests;
