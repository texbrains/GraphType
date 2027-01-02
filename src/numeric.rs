//! Bounded, real-valued numerical expressions. The AST is independent of
//! drawing state; callers supply variable values and optionally a plot's x.

mod ast;
mod derivative;
mod eval;
mod functions;
mod interval;
mod latex;
mod parser;

pub use ast::{BoundFunction, Expr};
use ast::{Node, NodeKind};
pub use eval::EvalError;
use functions::{Binary, Function};
pub(crate) use interval::polar_enclosure;
pub use interval::Continuity;
pub(crate) use latex::latex_identifier;

const MAX_BYTES: usize = 16 * 1024;
const MAX_NODES: usize = 1024;
const MAX_DEPTH: usize = 64;
pub const MAX_EVAL_STEPS: usize = 2048;

#[cfg(test)]
mod tests;
