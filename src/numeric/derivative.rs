//! First-order automatic differentiation of the real expression AST.
//! Undefined derivatives are rejected, never replaced by a secant.
use super::{Binary, BoundFunction, Expr, Function, NodeKind, MAX_EVAL_STEPS};
use std::sync::Arc;

#[derive(Clone, Copy)]
struct Dual {
    v: f64,
    d: f64,
    constant: bool,
}
impl Dual {
    fn constant(v: f64) -> Self {
        Self {
            v,
            d: 0.,
            constant: true,
        }
    }
    fn variable(v: f64) -> Self {
        Self {
            v,
            d: 1.,
            constant: false,
        }
    }
    fn checked(self) -> Option<Self> {
        (self.v.is_finite() && self.d.is_finite()).then_some(self)
    }
}
type Resolve<'a> = dyn Fn(&str) -> Option<Dual> + 'a;
type Calls<'a> = dyn Fn(&str) -> Option<Arc<BoundFunction>> + 'a;
impl Expr {
    pub(crate) fn derivative(
        &self,
        local: &str,
        value: f64,
        resolve: impl Fn(&str) -> Option<f64>,
        calls: impl Fn(&str) -> Option<Arc<BoundFunction>>,
    ) -> Option<(f64, f64)> {
        let mut remaining = MAX_EVAL_STEPS;
        let d = self.dual(
            self.root,
            &|name| {
                if name == local {
                    Some(Dual::variable(value))
                } else {
                    resolve(name).map(Dual::constant)
                }
            },
            &calls,
            &mut remaining,
        )?;
        Some((d.v, d.d))
    }
    fn dual(
        &self,
        i: usize,
        resolve: &Resolve<'_>,
        calls: &Calls<'_>,
        remaining: &mut usize,
    ) -> Option<Dual> {
        *remaining = remaining.checked_sub(1)?;
        let d = match &self.nodes[i].kind {
            NodeKind::Number(v) => Dual::constant(*v),
            NodeKind::Variable(i) => resolve(&self.variables[*i].0)?,
            NodeKind::Negate(i) => {
                let a = self.dual(*i, resolve, calls, remaining)?;
                Dual {
                    v: -a.v,
                    d: -a.d,
                    ..a
                }
            }
            NodeKind::Binary(op, a, b) => {
                let a = self.dual(*a, resolve, calls, remaining)?;
                let b = self.dual(*b, resolve, calls, remaining)?;
                let v = op.eval(a.v, b.v).ok()?;
                let constant = a.constant && b.constant;
                let d = if constant {
                    0.
                } else {
                    match op {
                        Binary::Add => a.d + b.d,
                        Binary::Subtract => a.d - b.d,
                        Binary::Multiply => a.d.mul_add(b.v, a.v * b.d),
                        Binary::Divide => (a.d - v * b.d) / b.v,
                        Binary::Power if b.constant && b.v == 1. => a.d,
                        Binary::Power if b.constant && b.v == 0. => 0.,
                        Binary::Power if b.constant && (a.v > 0. || b.v.fract() == 0.) => {
                            b.v * a.v.powf(b.v - 1.) * a.d
                        }
                        Binary::Power if a.v > 0. => v * (b.d * a.v.ln() + b.v * a.d / a.v),
                        _ => return None,
                    }
                };
                Dual { v, d, constant }
            }
            NodeKind::NamedCall(index, arg) => {
                let a = self.dual(*arg, resolve, calls, remaining)?;
                let b = calls(&self.calls[*index].0)?;
                if !b.expression.calls.is_empty() {
                    return None;
                }
                b.expression.dual(
                    b.expression.root,
                    &|n| {
                        if n == "x" {
                            Some(a)
                        } else {
                            b.captures.get(n).copied().map(Dual::constant)
                        }
                    },
                    &|_| None,
                    remaining,
                )?
            }
            NodeKind::Call(f, args) => {
                let a = self.dual(args[0], resolve, calls, remaining)?;
                if *f == Function::If {
                    // Only conditions independent of the differentiated variable
                    // are certified differentiable by this initial AD implementation.
                    if !a.constant {
                        return None;
                    }
                    self.dual(
                        args[if a.v != 0. { 1 } else { 2 }],
                        resolve,
                        calls,
                        remaining,
                    )?
                } else if matches!(f, Function::Min | Function::Max) {
                    let b = self.dual(args[1], resolve, calls, remaining)?;
                    if a.v == b.v {
                        if a.constant && b.constant {
                            Dual::constant(a.v)
                        } else {
                            return None;
                        }
                    } else if (a.v < b.v) == (*f == Function::Min) {
                        a
                    } else {
                        b
                    }
                } else {
                    let v = f.unary(a.v).ok()?;
                    if a.constant {
                        Dual::constant(v)
                    } else {
                        let factor = match f {
                            Function::Sin => a.v.cos(),
                            Function::Cos => -a.v.sin(),
                            Function::Tan => 1. + v * v,
                            Function::Asin => 1. / (1. - a.v * a.v).sqrt(),
                            Function::Acos => -1. / (1. - a.v * a.v).sqrt(),
                            Function::Atan => 1. / (1. + a.v * a.v),
                            Function::Sqrt => 0.5 / v,
                            Function::Exp => v,
                            Function::Ln => 1. / a.v,
                            Function::Log10 => 1. / (a.v * std::f64::consts::LN_10),
                            Function::Abs if a.v != 0. => a.v.signum(),
                            Function::Floor | Function::Ceil if a.v.fract() != 0. => 0.,
                            _ => return None,
                        };
                        Dual {
                            v,
                            d: factor * a.d,
                            constant: false,
                        }
                    }
                }
            }
        };
        d.checked()
    }
}
