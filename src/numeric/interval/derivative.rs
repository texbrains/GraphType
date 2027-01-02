//! Differentiability and derivative bounds on finite intervals.
use super::*;

// Interval automatic differentiation for checking a candidate root or tangent.
// A nonsmooth/uncertain node must not acquire a derivative from a rounded
// point value. Use the same finite-domain and outward rounding policy as
// ordinary enclosures, without relying on the display sampler.
#[derive(Clone, Copy)]
struct RangeDual {
    v: Interval,
    d: Interval,
    constant: bool,
}
impl RangeDual {
    fn constant(v: f64) -> Self {
        Self {
            v: Interval::exact(v),
            d: Interval::exact(0.),
            constant: true,
        }
    }
}
fn plus(a: Interval, b: Interval) -> Option<Interval> {
    defined(binary(Binary::Add, a, b))
}
fn minus(a: Interval, b: Interval) -> Option<Interval> {
    defined(binary(Binary::Subtract, a, b))
}
impl Expr {
    pub(crate) fn derivative_range(
        &self,
        local: &str,
        limits: [f64; 2],
        resolve: impl Fn(&str) -> Option<f64>,
        calls: impl Fn(&str) -> Option<Arc<BoundFunction>>,
    ) -> Option<[f64; 2]> {
        self.derivative_range_with(local, limits, |n| resolve(n).map(|v| [v, v]), calls)
    }
    pub(crate) fn derivative_range_with(
        &self,
        local: &str,
        limits: [f64; 2],
        resolve: impl Fn(&str) -> Option<[f64; 2]>,
        calls: impl Fn(&str) -> Option<Arc<BoundFunction>>,
    ) -> Option<[f64; 2]> {
        let variable = RangeDual {
            v: Interval::new(limits[0], limits[1])?,
            d: Interval::exact(1.),
            constant: false,
        };
        let mut remaining = MAX_EVAL_STEPS;
        let d = self
            .range_dual(
                self.root,
                &|n| {
                    if n == local {
                        Some(variable)
                    } else {
                        let r = resolve(n)?;
                        Some(RangeDual {
                            v: Interval::new(r[0], r[1])?,
                            d: Interval::exact(0.),
                            constant: true,
                        })
                    }
                },
                &calls,
                &mut remaining,
            )?
            .d;
        Some([d.lo, d.hi])
    }
    fn range_dual(
        &self,
        i: usize,
        resolve: &dyn Fn(&str) -> Option<RangeDual>,
        calls: &dyn Fn(&str) -> Option<Arc<BoundFunction>>,
        remaining: &mut usize,
    ) -> Option<RangeDual> {
        *remaining = remaining.checked_sub(1)?;
        let exact = Interval::exact;
        let out = match &self.nodes[i].kind {
            NodeKind::Number(v) => RangeDual::constant(*v),
            NodeKind::Variable(i) => resolve(&self.variables[*i].0)?,
            NodeKind::Negate(i) => {
                let a = self.range_dual(*i, resolve, calls, remaining)?;
                RangeDual {
                    v: a.v.negate(),
                    d: a.d.negate(),
                    ..a
                }
            }
            NodeKind::Binary(op, a, b) => {
                let a = self.range_dual(*a, resolve, calls, remaining)?;
                let b = self.range_dual(*b, resolve, calls, remaining)?;
                let v = defined(binary(*op, a.v, b.v))?;
                let constant = a.constant && b.constant;
                let d = if constant {
                    exact(0.)
                } else {
                    match op {
                        Binary::Add => plus(a.d, b.d)?,
                        Binary::Subtract => minus(a.d, b.d)?,
                        Binary::Multiply => plus(a.d.product(b.v)?, a.v.product(b.d)?)?,
                        Binary::Divide => minus(a.d, v.product(b.d)?)?.quotient(b.v)?,
                        Binary::Power if b.constant && b.v.is_exact() && b.v.lo == 1. => a.d,
                        Binary::Power if b.constant && b.v.is_exact() && b.v.lo == 0. => exact(0.),
                        Binary::Power
                            if b.constant
                                && b.v.is_exact()
                                && (a.v.lo > 0. || b.v.lo.fract() == 0.) =>
                        {
                            b.v.product(defined(power(a.v, exact(b.v.lo - 1.)))?)?
                                .product(a.d)?
                        }
                        Binary::Power if a.v.lo > 0. => v.product(plus(
                            b.d.product(a.v.monotone(f64::ln)?)?,
                            b.v.product(a.d.quotient(a.v)?)?,
                        )?)?,
                        _ => return None,
                    }
                };
                RangeDual { v, d, constant }
            }
            NodeKind::NamedCall(index, arg) => {
                let a = self.range_dual(*arg, resolve, calls, remaining)?;
                let f = calls(&self.calls[*index].0)?;
                if !f.expression.calls.is_empty() {
                    return None;
                }
                f.expression.range_dual(
                    f.expression.root,
                    &|n| {
                        if n == "x" {
                            Some(a)
                        } else {
                            f.captures.get(n).copied().map(RangeDual::constant)
                        }
                    },
                    &|_| None,
                    remaining,
                )?
            }
            NodeKind::Call(f, args) => {
                let a = self.range_dual(args[0], resolve, calls, remaining)?;
                if *f == Function::If {
                    if !a.constant || (!a.v.is_exact() && a.v.contains_zero()) {
                        return None;
                    }
                    self.range_dual(
                        args[if !a.v.contains_zero() { 1 } else { 2 }],
                        resolve,
                        calls,
                        remaining,
                    )?
                } else if matches!(f, Function::Min | Function::Max) {
                    let b = self.range_dual(args[1], resolve, calls, remaining)?;
                    if a.constant && b.constant {
                        let op = if *f == Function::Min {
                            f64::min
                        } else {
                            f64::max
                        };
                        RangeDual {
                            v: Interval {
                                lo: op(a.v.lo, b.v.lo),
                                hi: op(a.v.hi, b.v.hi),
                            },
                            d: exact(0.),
                            constant: true,
                        }
                    } else if a.v.hi < b.v.lo {
                        if *f == Function::Min {
                            a
                        } else {
                            b
                        }
                    } else if b.v.hi < a.v.lo {
                        if *f == Function::Min {
                            b
                        } else {
                            a
                        }
                    } else {
                        return None;
                    }
                } else {
                    let v = defined(unary(*f, a.v, true))?;
                    if a.constant {
                        RangeDual {
                            v,
                            d: exact(0.),
                            constant: true,
                        }
                    } else {
                        let squared = || defined(power(a.v, exact(2.)));
                        let factor = match f {
                            Function::Sin => a.v.trig_extrema(true),
                            Function::Cos => a.v.trig_extrema(false).negate(),
                            Function::Tan => plus(exact(1.), defined(power(v, exact(2.)))?)?,
                            Function::Asin | Function::Acos => {
                                let denominator = defined(unary(
                                    Function::Sqrt,
                                    minus(exact(1.), squared()?)?,
                                    true,
                                ))?;
                                let d = exact(1.).quotient(denominator)?;
                                if *f == Function::Acos {
                                    d.negate()
                                } else {
                                    d
                                }
                            }
                            Function::Atan => exact(1.).quotient(plus(exact(1.), squared()?)?)?,
                            Function::Sqrt => exact(0.5).quotient(v)?,
                            Function::Exp => v,
                            Function::Ln => exact(1.).quotient(a.v)?,
                            Function::Log10 => {
                                exact(1.).quotient(a.v.product(exact(std::f64::consts::LN_10))?)?
                            }
                            Function::Abs if a.v.lo > 0. => exact(1.),
                            Function::Abs if a.v.hi < 0. => exact(-1.),
                            Function::Floor | Function::Ceil
                                if a.v.lo.floor() == a.v.hi.floor()
                                    && a.v.lo.fract() != 0.
                                    && a.v.hi.fract() != 0. =>
                            {
                                exact(0.)
                            }
                            _ => return None,
                        };
                        RangeDual {
                            v,
                            d: factor.product(a.d)?,
                            constant: false,
                        }
                    }
                }
            }
        };
        Some(out)
    }
}
