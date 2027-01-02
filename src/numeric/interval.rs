//! Conservative continuity screening for bounded adaptive plotting. Enclosures
//! are outward-rounded and unsupported/ambiguous domains remain uncertain.
//! This is not a symbolic continuity proof for arbitrary mathematical functions.
use super::functions::{tan_interval_has_nominal_pole, TAN_PHASE_LIMIT};
use super::{Binary, BoundFunction, Expr, Function, NodeKind, MAX_EVAL_STEPS};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Continuity {
    Continuous,
    Undefined,
    Uncertain,
}

#[derive(Clone, Copy)]
struct Interval {
    lo: f64,
    hi: f64,
}

impl Interval {
    fn exact(x: f64) -> Self {
        Self { lo: x, hi: x }
    }

    fn new(lo: f64, hi: f64) -> Option<Self> {
        (lo.is_finite() && hi.is_finite() && lo <= hi).then_some(Self { lo, hi })
    }

    fn rounded(lo: f64, hi: f64) -> Option<Self> {
        Self::new(lo.next_down(), hi.next_up())
    }

    // Reserve an additional allowance for platform transcendental evaluation,
    // not just the final floating point rounding of elementary operations.
    fn transcendental(lo: f64, hi: f64) -> Option<Self> {
        let padding = |v: f64| 16. * f64::EPSILON * v.abs().max(f64::MIN_POSITIVE);
        Self::rounded(lo - padding(lo), hi + padding(hi))
    }

    fn is_exact(self) -> bool {
        self.lo == self.hi
    }

    fn contains_zero(self) -> bool {
        self.lo <= 0. && self.hi >= 0.
    }

    fn negate(self) -> Self {
        Self {
            lo: -self.hi,
            hi: -self.lo,
        }
    }

    fn abs(self) -> Self {
        Self {
            lo: if self.contains_zero() {
                0.
            } else {
                self.lo.abs().min(self.hi.abs())
            },
            hi: self.lo.abs().max(self.hi.abs()),
        }
    }

    fn corners(self, other: Self, op: impl Fn(f64, f64) -> f64) -> Option<Self> {
        let values = [
            op(self.lo, other.lo),
            op(self.lo, other.hi),
            op(self.hi, other.lo),
            op(self.hi, other.hi),
        ];
        if !values.iter().all(|x| x.is_finite()) {
            return None;
        }
        let lo = values.into_iter().fold(f64::INFINITY, f64::min);
        let hi = values.into_iter().fold(f64::NEG_INFINITY, f64::max);
        Self::rounded(lo, hi)
    }

    fn product(self, other: Self) -> Option<Self> {
        self.corners(other, |a, b| a * b)
    }

    fn quotient(self, other: Self) -> Option<Self> {
        if other.contains_zero() {
            None
        } else {
            self.corners(other, |a, b| a / b)
        }
    }

    fn monotone(self, f: impl Fn(f64) -> f64) -> Option<Self> {
        let (a, b) = (f(self.lo), f(self.hi));
        if !a.is_finite() || !b.is_finite() {
            return None;
        }
        Self::transcendental(a.min(b), a.max(b))
    }

    fn trig(self, cosine: bool) -> Self {
        // sin and cos are 1-Lipschitz. For wide/very large arguments use
        // their full range rather than trust a periodic argument reduction.
        let width = (self.hi - self.lo).next_up();
        if width >= 2. || self.lo.abs().max(self.hi.abs()) > 1_000_000. {
            return Self { lo: -1., hi: 1. };
        }
        let midpoint = self.lo.midpoint(self.hi);
        let radius = (midpoint - self.lo).max(self.hi - midpoint).next_up();
        let center = if cosine {
            midpoint.cos()
        } else {
            midpoint.sin()
        };
        let margin = (radius + 16. * f64::EPSILON).next_up();
        Self {
            lo: (center - margin).next_down().max(-1.),
            hi: (center + margin).next_up().min(1.),
        }
    }
    /// Tighter endpoint/extrema enclosure for parameterized curves. Expand
    /// the tested angle by a conservative periodic-reduction ULP margin,
    /// so a critical point lying on a rounded interval boundary is included.
    /// Large or wide arguments retain the full conservative trigonometric range.
    fn trig_extrema(self, cosine: bool) -> Self {
        let magnitude = self.lo.abs().max(self.hi.abs());
        if magnitude > 1_000_000. || (self.hi - self.lo).next_up() >= std::f64::consts::TAU {
            return Self { lo: -1., hi: 1. };
        }
        let (a, b) = if cosine {
            (self.lo.cos(), self.hi.cos())
        } else {
            (self.lo.sin(), self.hi.sin())
        };
        let padding = 16. * f64::EPSILON;
        let mut lo = (a.min(b) - padding).next_down().max(-1.);
        let mut hi = (a.max(b) + padding).next_up().min(1.);
        let angle_error = (32. * f64::EPSILON * magnitude.max(1.)).next_up();
        let contains = |critical: f64| {
            let first = ((self.lo - angle_error - critical) / std::f64::consts::TAU)
                .next_down()
                .ceil();
            let last = ((self.hi + angle_error - critical) / std::f64::consts::TAU)
                .next_up()
                .floor();
            first <= last
        };
        let (max_at, min_at) = if cosine {
            (0., std::f64::consts::PI)
        } else {
            (std::f64::consts::FRAC_PI_2, -std::f64::consts::FRAC_PI_2)
        };
        if contains(max_at) {
            hi = 1.;
        }
        if contains(min_at) {
            lo = -1.;
        }
        Self { lo, hi }
    }
}

#[derive(Clone, Copy)]
struct LocalRange<'a> {
    name: &'a str,
    interval: Interval,
    second: Option<(&'a str, Interval)>,
    tight_trig: bool,
    tight_sign: bool,
}

#[derive(Clone, Copy)]
enum Enclosure {
    Defined(Interval),
    Undefined,
    Uncertain,
}

impl Enclosure {
    fn rounded(interval: Option<Interval>) -> Self {
        interval.map_or(Self::Uncertain, Self::Defined)
    }
    fn from_value(value: Result<f64, super::EvalError>) -> Self {
        match value {
            Ok(v) if v.is_finite() => Self::Defined(Interval::exact(v)),
            _ => Self::Undefined,
        }
    }
}

fn compare(op: Binary, a: Interval, b: Interval) -> Enclosure {
    let proven = match op {
        Binary::Less if a.hi < b.lo => Some(true),
        Binary::Less if a.lo >= b.hi => Some(false),
        Binary::LessEqual if a.hi <= b.lo => Some(true),
        Binary::LessEqual if a.lo > b.hi => Some(false),
        Binary::Greater if a.lo > b.hi => Some(true),
        Binary::Greater if a.hi <= b.lo => Some(false),
        Binary::GreaterEqual if a.lo >= b.hi => Some(true),
        Binary::GreaterEqual if a.hi < b.lo => Some(false),
        Binary::Equal if a.hi < b.lo || b.hi < a.lo => Some(false),
        Binary::NotEqual if a.hi < b.lo || b.hi < a.lo => Some(true),
        _ => None,
    };
    proven.map_or(Enclosure::Uncertain, |yes| {
        Enclosure::Defined(Interval::exact(f64::from(yes)))
    })
}

fn power(base: Interval, exponent: Interval) -> Enclosure {
    if exponent.is_exact() {
        let b = exponent.lo;
        if b == 0. {
            return if base.contains_zero() {
                Enclosure::Uncertain
            } else {
                Enclosure::Defined(Interval::exact(1.))
            };
        }
        if b.fract() == 0. {
            if b < 0. && base.contains_zero() {
                return Enclosure::Uncertain;
            }
            // For negative integers use an enclosure of the positive power
            // followed by reciprocal; if an intermediate over/underflows we
            // conservatively decline certification.
            let e = b.abs();
            let a = base.lo.powf(e);
            let z = base.hi.powf(e);
            if !a.is_finite() || !z.is_finite() {
                return Enclosure::Uncertain;
            }
            let lo = if e % 2. == 0. && base.contains_zero() {
                0.
            } else {
                a.min(z)
            };
            let hi = a.max(z);
            let Some(p) = Interval::transcendental(lo, hi) else {
                return Enclosure::Uncertain;
            };
            return if b > 0. {
                Enclosure::Defined(p)
            } else {
                Enclosure::rounded(Interval::exact(1.).quotient(p))
            };
        }
        if base.hi < 0. || (base.hi == 0. && b < 0.) {
            return Enclosure::Undefined;
        }
        if base.lo < 0. || (base.lo == 0. && b < 0.) {
            return Enclosure::Uncertain;
        }
        return Enclosure::rounded(base.monotone(|x| x.powf(b)));
    }
    // Nonconstant real exponents are continuous only over strictly positive
    // bases; bound the exponent*ln(base) before certifying finite output.
    if base.lo <= 0. {
        return Enclosure::Uncertain;
    }
    let product = base.monotone(f64::ln).and_then(|v| v.product(exponent));
    Enclosure::rounded(product.and_then(|v| v.monotone(f64::exp)))
}

fn binary(op: Binary, a: Interval, b: Interval) -> Enclosure {
    if a.is_exact() && b.is_exact() {
        return Enclosure::from_value(op.eval(a.lo, b.lo));
    }
    if op.comparison() {
        return compare(op, a, b);
    }
    match op {
        Binary::Add => Enclosure::rounded(Interval::rounded(a.lo + b.lo, a.hi + b.hi)),
        Binary::Subtract => Enclosure::rounded(Interval::rounded(a.lo - b.hi, a.hi - b.lo)),
        Binary::Multiply => Enclosure::rounded(a.product(b)),
        Binary::Divide => {
            if b.is_exact() && b.lo == 0. {
                Enclosure::Undefined
            } else {
                Enclosure::rounded(a.quotient(b))
            }
        }
        Binary::Power => power(a, b),
        _ => unreachable!("comparison already handled"),
    }
}

// Exact sign implications remove artificial negative/positive subnormal
// bounds at zero, without assuming sign from finite probes. Only the region
// enclosure uses this tightening; legacy curve sampling is unchanged.
fn binary_sign(op: Binary, a: Interval, b: Interval, tight: bool) -> Enclosure {
    if tight && op == Binary::Power && b.is_exact() && b.lo == 2. && !a.is_exact() {
        let square = |x: f64| {
            let p = x * x;
            if !p.is_finite() {
                return None;
            }
            // A normal exact square has a representable FMA residual
            // (except near underflow, where we retain outward padding).
            let exact = x == 0. || (p > f64::MIN_POSITIVE * 1e32 && x.mul_add(x, -p) == 0.);
            Some(if exact {
                [p, p]
            } else {
                [p.next_down().max(0.), p.next_up()]
            })
        };
        if let (Some(l), Some(h)) = (square(a.lo), square(a.hi)) {
            let lo = if a.contains_zero() {
                0.
            } else {
                l[0].min(h[0])
            };
            return Enclosure::rounded(Interval::new(lo, l[1].max(h[1])));
        }
    }
    let result = binary(op, a, b);
    if !tight {
        return result;
    }
    let Enclosure::Defined(mut v) = result else {
        return result;
    };
    let same = (a.lo >= 0. && b.lo >= 0.) || (a.hi <= 0. && b.hi <= 0.);
    let opposite = (a.lo >= 0. && b.hi <= 0.) || (a.hi <= 0. && b.lo >= 0.);
    let (nonnegative, nonpositive) = match op {
        Binary::Add => (a.lo >= -b.lo, a.hi <= -b.hi),
        Binary::Subtract => (a.lo >= b.hi, a.hi <= b.lo),
        Binary::Multiply | Binary::Divide => (same, opposite),
        Binary::Power if b.is_exact() && b.lo.fract() == 0. && b.lo % 2. == 0. => (true, false),
        _ => (false, false),
    };
    if nonnegative {
        v.lo = v.lo.max(0.)
    }
    if nonpositive {
        v.hi = v.hi.min(0.)
    }
    Enclosure::Defined(v)
}

fn unary(function: Function, x: Interval, tight_trig: bool) -> Enclosure {
    if x.is_exact() {
        return Enclosure::from_value(function.unary(x.lo));
    }
    let trig = |cosine| {
        if tight_trig {
            x.trig_extrema(cosine)
        } else {
            x.trig(cosine)
        }
    };
    match function {
        Function::Sin => Enclosure::Defined(trig(false)),
        Function::Cos => Enclosure::Defined(trig(true)),
        Function::Tan => {
            if x.lo >= TAN_PHASE_LIMIT || x.hi <= -TAN_PHASE_LIMIT {
                return Enclosure::Undefined;
            }
            if x.lo <= -TAN_PHASE_LIMIT
                || x.hi >= TAN_PHASE_LIMIT
                || tan_interval_has_nominal_pole(x.lo, x.hi)
            {
                return Enclosure::Uncertain;
            }
            let cosine = trig(true);
            // Also screen mathematical poles (the nearest real odd half-pi
            // need not coincide with a nominal, rounded f64 multiple).
            if cosine.contains_zero() {
                return Enclosure::Uncertain;
            }
            Enclosure::rounded(trig(false).quotient(cosine))
        }
        Function::Sqrt if x.hi < 0. => Enclosure::Undefined,
        Function::Sqrt if x.lo < 0. => Enclosure::Uncertain,
        Function::Sqrt => Enclosure::rounded(x.monotone(f64::sqrt).map(|mut v| {
            v.lo = v.lo.max(0.);
            v
        })),
        Function::Ln | Function::Log10 if x.hi <= 0. => Enclosure::Undefined,
        Function::Ln | Function::Log10 if x.lo <= 0. => Enclosure::Uncertain,
        Function::Ln => Enclosure::rounded(x.monotone(f64::ln)),
        Function::Log10 => Enclosure::rounded(x.monotone(f64::log10)),
        Function::Asin | Function::Acos if x.hi < -1. || x.lo > 1. => Enclosure::Undefined,
        Function::Asin | Function::Acos if x.lo < -1. || x.hi > 1. => Enclosure::Uncertain,
        Function::Asin => Enclosure::rounded(x.monotone(f64::asin)),
        Function::Acos => Enclosure::rounded(x.monotone(f64::acos)),
        Function::Atan => Enclosure::rounded(x.monotone(f64::atan)),
        Function::Exp => Enclosure::rounded(x.monotone(f64::exp).map(|mut v| {
            v.lo = v.lo.max(0.);
            v
        })),
        Function::Abs => Enclosure::Defined(x.abs()),
        Function::Floor if x.lo.floor() == x.hi.floor() => {
            Enclosure::Defined(Interval::exact(x.lo.floor()))
        }
        Function::Ceil if x.lo.ceil() == x.hi.ceil() => {
            Enclosure::Defined(Interval::exact(x.lo.ceil()))
        }
        Function::Floor | Function::Ceil => Enclosure::Uncertain,
        _ => unreachable!("compiled unary function"),
    }
}

impl Expr {
    /// Screen an x interval conservatively. Continuous means all supported
    /// operations were enclosed in finite continuous domains; an uncertain
    /// result must be refined or omitted by a bounded sampler.
    pub fn continuity_on(
        &self,
        x_range: [f64; 2],
        resolve: impl Fn(&str) -> Option<f64>,
    ) -> Continuity {
        self.enclosure_on(x_range, resolve).0
    }

    /// A finite outward enclosure is returned only for screened continuous
    /// intervals. Plotters can compare it with sampled extrema to prevent
    /// a high-frequency curve from masquerading as a flat chord.
    pub fn enclosure_on(
        &self,
        x_range: [f64; 2],
        resolve: impl Fn(&str) -> Option<f64>,
    ) -> (Continuity, Option<[f64; 2]>) {
        self.enclosure_on_local("x", x_range, resolve)
    }

    pub fn enclosure_on_local(
        &self,
        local: &str,
        range: [f64; 2],
        resolve: impl Fn(&str) -> Option<f64>,
    ) -> (Continuity, Option<[f64; 2]>) {
        self.enclosure_with_functions(local, range, resolve, |_| None)
    }

    pub fn enclosure_with_functions(
        &self,
        local: &str,
        range: [f64; 2],
        resolve: impl Fn(&str) -> Option<f64>,
        functions: impl Fn(&str) -> Option<Arc<BoundFunction>>,
    ) -> (Continuity, Option<[f64; 2]>) {
        let Some(x) = Interval::new(range[0], range[1]) else {
            return (Continuity::Uncertain, None);
        };
        let mut remaining = MAX_EVAL_STEPS;
        let local = LocalRange {
            name: local,
            interval: x,
            second: None,
            tight_trig: local != "x",
            tight_sign: false,
        };
        match self.enclose(
            self.root,
            local,
            &|n| resolve(n).filter(|v| v.is_finite()).map(Interval::exact),
            &functions,
            &mut remaining,
        ) {
            Enclosure::Defined(v) => (Continuity::Continuous, Some([v.lo, v.hi])),
            Enclosure::Undefined => (Continuity::Undefined, None),
            Enclosure::Uncertain => (Continuity::Uncertain, None),
        }
    }

    pub(crate) fn enclosure_with_ranges(
        &self,
        resolve: impl Fn(&str) -> Option<[f64; 2]>,
        functions: impl Fn(&str) -> Option<Arc<BoundFunction>>,
    ) -> Option<[f64; 2]> {
        let mut remaining = MAX_EVAL_STEPS;
        // An empty local name cannot occur in a validated expression.
        let local = LocalRange {
            name: "",
            interval: Interval::exact(0.),
            second: None,
            tight_trig: true,
            tight_sign: false,
        };
        let v = defined(self.enclose(
            self.root,
            local,
            &|n| {
                let r = resolve(n)?;
                Interval::new(r[0], r[1])
            },
            &functions,
            &mut remaining,
        ))?;
        Some([v.lo, v.hi])
    }
    /// Screen an actual two-dimensional local box; captured scalars and bound
    /// named functions remain in their existing closed lexical environments.
    pub fn enclosure_box_with_functions(
        &self,
        x: [f64; 2],
        y: [f64; 2],
        resolve: impl Fn(&str) -> Option<f64>,
        functions: impl Fn(&str) -> Option<Arc<BoundFunction>>,
    ) -> (Continuity, Option<[f64; 2]>) {
        self.enclosure_box_mode(x, y, resolve, functions, false)
    }

    pub(crate) fn enclosure_region_with_functions(
        &self,
        x: [f64; 2],
        y: [f64; 2],
        resolve: impl Fn(&str) -> Option<f64>,
        functions: impl Fn(&str) -> Option<Arc<BoundFunction>>,
    ) -> (Continuity, Option<[f64; 2]>) {
        self.enclosure_box_mode(x, y, resolve, functions, true)
    }

    fn enclosure_box_mode(
        &self,
        x: [f64; 2],
        y: [f64; 2],
        resolve: impl Fn(&str) -> Option<f64>,
        functions: impl Fn(&str) -> Option<Arc<BoundFunction>>,
        tight_sign: bool,
    ) -> (Continuity, Option<[f64; 2]>) {
        let (Some(x), Some(y)) = (Interval::new(x[0], x[1]), Interval::new(y[0], y[1])) else {
            return (Continuity::Uncertain, None);
        };
        let mut remaining = MAX_EVAL_STEPS;
        let local = LocalRange {
            name: "x",
            interval: x,
            second: Some(("y", y)),
            tight_trig: false,
            tight_sign,
        };
        match self.enclose(
            self.root,
            local,
            &|n| resolve(n).filter(|v| v.is_finite()).map(Interval::exact),
            &functions,
            &mut remaining,
        ) {
            Enclosure::Defined(v) => (Continuity::Continuous, Some([v.lo, v.hi])),
            Enclosure::Undefined => (Continuity::Undefined, None),
            Enclosure::Uncertain => (Continuity::Uncertain, None),
        }
    }

    pub fn continuous_on(&self, x_range: [f64; 2], resolve: impl Fn(&str) -> Option<f64>) -> bool {
        self.continuity_on(x_range, resolve) == Continuity::Continuous
    }

    fn enclose(
        &self,
        index: usize,
        local: LocalRange<'_>,
        resolve: &(impl Fn(&str) -> Option<Interval> + ?Sized),
        functions: &(impl Fn(&str) -> Option<Arc<BoundFunction>> + ?Sized),
        remaining: &mut usize,
    ) -> Enclosure {
        let Some(budget) = remaining.checked_sub(1) else {
            return Enclosure::Uncertain;
        };
        *remaining = budget;
        match &self.nodes[index].kind {
            NodeKind::Number(value) => Enclosure::Defined(Interval::exact(*value)),
            NodeKind::Variable(i) => {
                let name = &self.variables[*i].0;
                if name == local.name {
                    Enclosure::Defined(local.interval)
                } else if let Some((_, value)) = local.second.filter(|(n, _)| *n == name) {
                    Enclosure::Defined(value)
                } else {
                    resolve(name).map_or(Enclosure::Undefined, Enclosure::Defined)
                }
            }
            NodeKind::Negate(child) => {
                match self.enclose(*child, local, resolve, functions, remaining) {
                    Enclosure::Defined(v) => Enclosure::Defined(v.negate()),
                    other => other,
                }
            }
            NodeKind::Binary(op, a, b) => {
                let a = self.enclose(*a, local, resolve, functions, remaining);
                if matches!(a, Enclosure::Undefined) {
                    return a;
                }
                let b = self.enclose(*b, local, resolve, functions, remaining);
                match (a, b) {
                    (Enclosure::Defined(a), Enclosure::Defined(b)) => {
                        binary_sign(*op, a, b, local.tight_sign)
                    }
                    (_, Enclosure::Undefined) => Enclosure::Undefined,
                    _ => Enclosure::Uncertain,
                }
            }
            NodeKind::NamedCall(index, argument) => {
                let argument = match self.enclose(*argument, local, resolve, functions, remaining) {
                    Enclosure::Defined(v) => v,
                    other => return other,
                };
                let name = &self.calls[*index].0;
                let Some(binding) = functions(name).filter(|f| f.expression.calls.is_empty())
                else {
                    return Enclosure::Undefined;
                };
                let capture: &dyn Fn(&str) -> Option<Interval> = &|name| {
                    binding
                        .captures
                        .get(name)
                        .copied()
                        .filter(|v| v.is_finite())
                        .map(Interval::exact)
                };
                let no_calls: &dyn Fn(&str) -> Option<Arc<BoundFunction>> = &|_| None;
                binding.expression.enclose(
                    binding.expression.root,
                    LocalRange {
                        name: "x",
                        interval: argument,
                        second: None,
                        tight_trig: local.tight_trig,
                        tight_sign: local.tight_sign,
                    },
                    capture,
                    no_calls,
                    remaining,
                )
            }
            NodeKind::Call(function, args) => {
                let a = match self.enclose(args[0], local, resolve, functions, remaining) {
                    Enclosure::Defined(a) => a,
                    other => return other,
                };
                match function {
                    Function::If => {
                        if a.is_exact() && a.lo == 0. {
                            self.enclose(args[2], local, resolve, functions, remaining)
                        } else if !a.contains_zero() {
                            self.enclose(args[1], local, resolve, functions, remaining)
                        } else {
                            Enclosure::Uncertain
                        }
                    }
                    Function::Min | Function::Max => {
                        match self.enclose(args[1], local, resolve, functions, remaining) {
                            Enclosure::Defined(b) => {
                                let op = if matches!(function, Function::Min) {
                                    f64::min
                                } else {
                                    f64::max
                                };
                                Enclosure::Defined(Interval {
                                    lo: op(a.lo, b.lo),
                                    hi: op(a.hi, b.hi),
                                })
                            }
                            other => other,
                        }
                    }
                    _ => unary(*function, a, local.tight_trig),
                }
            }
        }
    }
}

fn defined(value: Enclosure) -> Option<Interval> {
    match value {
        Enclosure::Defined(v) => Some(v),
        _ => None,
    }
}
mod derivative;

/// Bound polar radius*cos(theta), radius*sin(theta) using the same
/// outward-rounded interval policy as expression screening.
pub(crate) fn polar_enclosure(radius: [f64; 2], theta: [f64; 2]) -> Option<[[f64; 2]; 2]> {
    let radius = Interval::new(radius[0], radius[1])?;
    let theta = Interval::new(theta[0], theta[1])?;
    let x = radius.product(theta.trig_extrema(true))?;
    let y = radius.product(theta.trig_extrema(false))?;
    Some([[x.lo, x.hi], [y.lo, y.hi]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(expr: &str, range: [f64; 2]) -> Continuity {
        Expr::parse(expr).unwrap().continuity_on(range, |_| None)
    }

    #[test]
    fn rational_and_trigonometric_shifted_poles_cannot_be_certified() {
        // A five-sample plot may have no probe exactly on this pole.
        assert_eq!(on("1/(x-0.123456)", [0., 1.]), Continuity::Uncertain);
        assert_eq!(on("1/(x-0.123456)", [0.124, 1.]), Continuity::Continuous);
        assert_eq!(on("1/(x-0.123456)", [-1., 0.123]), Continuity::Continuous);
        assert_eq!(on("1/(x-x)", [-1., 1.]), Continuity::Uncertain); // dependency overestimate
        assert_eq!(on("1/0", [-1., 1.]), Continuity::Undefined);
        assert_eq!(on("tan(x)", [1.5, 1.7]), Continuity::Uncertain);
        assert_eq!(on("tan(x)", [0., 0.5]), Continuity::Continuous);
        assert_eq!(on("tan(x)", [1.7, 2.]), Continuity::Continuous);
        assert_eq!(on("tan(x-0.123456)", [1.6, 1.8]), Continuity::Uncertain);
        assert_eq!(on("tan(x)", [1e10, 1e10 + 0.1]), Continuity::Uncertain);
        assert_eq!(on("sin(100000*x)", [-1., 1.]), Continuity::Continuous);
        assert_eq!(on("1/sin(100000*x)", [-1., 1.]), Continuity::Uncertain);
    }

    #[test]
    fn domains_piecewise_jumps_and_rounding_are_screened_conservatively() {
        for (expr, range, expected) in [
            ("sqrt(x)", [-2., -1.], Continuity::Undefined),
            ("sqrt(x)", [-1., 1.], Continuity::Uncertain),
            ("sqrt(x)", [0., 1.], Continuity::Continuous),
            ("ln(x)", [-1., 0.], Continuity::Undefined),
            ("ln(x)", [0., 1.], Continuity::Uncertain),
            ("ln(x)", [0.1, 1.], Continuity::Continuous),
            ("asin(x)", [2., 3.], Continuity::Undefined),
            ("acos(x)", [0.9, 1.1], Continuity::Uncertain),
            ("asin(x)", [-1., 1.], Continuity::Continuous),
            ("if(x<0,-1,1)", [-1., 1.], Continuity::Uncertain),
            (
                "if(x<0,sqrt(-x),sqrt(x))",
                [-2., -1.],
                Continuity::Continuous,
            ),
            ("if(x<0,sqrt(-x),sqrt(x))", [0., 2.], Continuity::Continuous),
            ("if(0,1/0,2)", [-1., 1.], Continuity::Continuous),
            ("if(1,1/0,2)", [-1., 1.], Continuity::Undefined),
            ("floor(x)", [0.2, 0.8], Continuity::Continuous),
            ("floor(x)", [0.2, 1.2], Continuity::Uncertain),
            ("ceil(x)", [0.2, 0.8], Continuity::Continuous),
            ("ceil(x)", [-0.2, 0.2], Continuity::Uncertain),
            ("exp(x)", [700., 720.], Continuity::Uncertain),
            ("x^2", [-2., 2.], Continuity::Continuous),
            ("x^-2", [-1., 1.], Continuity::Uncertain),
            ("x^0.5", [-2., -1.], Continuity::Undefined),
            ("x^0.5", [-1., 1.], Continuity::Uncertain),
            ("x^0.5", [0., 1.], Continuity::Continuous),
            ("max(x,0)", [-1., 1.], Continuity::Continuous),
        ] {
            assert_eq!(on(expr, range), expected, "{expr} {range:?}");
        }
        let expr = Expr::parse("1/(x-a)").unwrap();
        assert!(!expr.continuous_on([0., 2.], |name| (name == "a").then_some(1.)));
    }

    #[test]
    fn finite_enclosures_reject_flat_alias_and_cover_numerical_samples() {
        let fast = Expr::parse("sin(800*pi*x)").unwrap();
        let (status, span) = fast.enclosure_on([0., 1.], |_| None);
        assert_eq!(status, Continuity::Continuous);
        assert_eq!(span, Some([-1., 1.]));
        for i in 0..=4 {
            assert!(fast.eval(Some(f64::from(i) / 4.), |_| None).unwrap().abs() < 1e-10);
        }
        // The enclosing range detects the oscillations despite coincident
        // five-point samples. It also forbids a false offscreen shortcut.
        for (text, range) in [
            ("x^2", [-2., 3.]),
            ("1/(x-0.123456)", [0.124, 1.]),
            ("sqrt(x)", [0., 3.]),
            ("tan(x)", [1.7, 2.]),
            ("sin(x)+cos(2*x)", [-1., 2.]),
            ("2^x", [-2., 3.]),
            ("(-2)^3", [-2., 3.]),
            ("x^-3", [0.1, 3.]),
            ("ln(x)", [0.1, 5.]),
        ] {
            let expr = Expr::parse(text).unwrap();
            let (status, bounds) = expr.enclosure_on(range, |_| None);
            assert_eq!(status, Continuity::Continuous, "{text}");
            let [lo, hi] = bounds.unwrap();
            for i in 0..=128 {
                let x = range[0] + (range[1] - range[0]) * (f64::from(i) / 128.);
                let y = expr.eval(Some(x), |_| None).unwrap();
                assert!(y >= lo && y <= hi, "{text} at {x}: {y} outside [{lo},{hi}]");
            }
        }
    }
    #[test]
    fn parameter_trig_extrema_and_polar_bounds_cover_samples_and_critical_points() {
        let pi = std::f64::consts::PI;
        for (lo, hi) in [
            (-2.0, 2.0),
            (pi / 2. - 0.0001, pi / 2. + 0.0001),
            (-pi / 2. - 0.0001, -pi / 2. + 0.0001),
            (2. * pi - 0.0001, 2. * pi + 0.0001),
            (1.7, 2.),
            (999999.7, 999999.9),
            (-999999.9, -999999.7),
        ] {
            for function in ["sin", "cos"] {
                let expr = Expr::parse(&format!("{function}(t)")).unwrap();
                let (status, bounds) = expr.enclosure_on_local("t", [lo, hi], |_| None);
                assert_eq!(status, Continuity::Continuous);
                let [min, max] = bounds.unwrap();
                for i in 0..=256 {
                    let t = lo + (hi - lo) * (f64::from(i) / 256.);
                    let actual = expr.eval_local("t", t, |_| None).unwrap();
                    assert!(
                        (min..=max).contains(&actual),
                        "{function}: {t} => {actual} outside {min}..{max}"
                    );
                }
            }
            let [[xmin, xmax], [ymin, ymax]] = polar_enclosure([-3., 2.], [lo, hi]).unwrap();
            for i in 0..=256 {
                let angle = lo + (hi - lo) * (f64::from(i) / 256.);
                for r in [-3., 0., 2.] {
                    assert!((xmin..=xmax).contains(&(r * angle.cos())));
                    assert!((ymin..=ymax).contains(&(r * angle.sin())));
                }
            }
        }
        let sin = Expr::parse("sin(t)").unwrap();
        let (_, tight) = sin.enclosure_on_local("t", [1.4, 1.7], |_| None);
        let [min, max] = tight.unwrap();
        assert!(min > 0.98 && max == 1.);
        assert_eq!(
            Expr::parse("tan(theta)")
                .unwrap()
                .enclosure_on_local("theta", [1.5, 1.7], |_| None)
                .0,
            Continuity::Uncertain
        );
    }
    #[test]
    fn semantic_equality_ignores_spans_but_retains_rename_locations() {
        let a = Expr::parse("x+y*x").unwrap();
        let b = Expr::parse("x + y * x").unwrap();
        assert_eq!(a, b);
        assert_ne!(a.variables(), b.variables());
        assert_ne!(a, Expr::parse("x + z * x").unwrap());
        assert_ne!(a, Expr::parse("(x + y) * x").unwrap());
    }

    #[test]
    fn tangent_interval_matches_scalar_domain_and_excludes_rounded_poles() {
        use std::f64::consts::FRAC_PI_2;
        let expr = Expr::parse("tan(x)").unwrap();
        for k in [-100000, -4, -3, -1, 0, 2, 3, 100000] {
            let pole = (2. * f64::from(k) + 1.) * FRAC_PI_2;
            assert_eq!(
                expr.continuity_on([pole, pole], |_| None),
                Continuity::Undefined
            );
            for x in [pole.next_down(), pole.next_up()] {
                let result = expr.eval(Some(x), |_| None).unwrap();
                assert_eq!(
                    expr.enclosure_on([x, x], |_| None),
                    (Continuity::Continuous, Some([result, result]))
                );
            }
            for interval in [
                [pole.next_down(), pole],
                [pole, pole.next_up()],
                [pole.next_down(), pole.next_up()],
            ] {
                assert_eq!(
                    expr.continuity_on(interval, |_| None),
                    Continuity::Uncertain
                );
            }
        }
        for text in ["tan(5*pi/2)/1e16", "0*tan(7*pi/2)", "tan(1e100)"] {
            assert_eq!(on(text, [-2., 2.]), Continuity::Undefined);
        }
        assert_eq!(on("tan(x)", [1e16, 1e16 + 10.]), Continuity::Undefined);
        assert_eq!(on("tan(x)", [-1e16 - 10., -1e16]), Continuity::Undefined);
        assert_eq!(on("if(0,tan(5*pi/2),x)", [-2., 2.]), Continuity::Continuous);
    }
}
