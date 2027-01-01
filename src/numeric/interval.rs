//! Conservative continuity screening for bounded adaptive plotting. Enclosures
//! are outward-rounded and unsupported/ambiguous domains remain uncertain.
//! This is not a symbolic continuity proof for arbitrary mathematical functions.
use super::{Binary, Expr, Function, NodeKind, MAX_EVAL_STEPS};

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

fn unary(function: Function, x: Interval) -> Enclosure {
    if x.is_exact() {
        return Enclosure::from_value(function.unary(x.lo));
    }
    match function {
        Function::Sin => Enclosure::Defined(x.trig(false)),
        Function::Cos => Enclosure::Defined(x.trig(true)),
        Function::Tan => {
            let cosine = x.trig(true);
            // EvalError rejects a machine-resolution pole as a domain error.
            if cosine.lo <= f64::EPSILON && cosine.hi >= -f64::EPSILON {
                return Enclosure::Uncertain;
            }
            Enclosure::rounded(x.trig(false).quotient(cosine))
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
        let Some(x) = Interval::new(x_range[0], x_range[1]) else {
            return (Continuity::Uncertain, None);
        };
        let mut remaining = MAX_EVAL_STEPS;
        match self.enclose(self.root, x, &resolve, &mut remaining) {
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
        x: Interval,
        resolve: &impl Fn(&str) -> Option<f64>,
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
                if name == "x" {
                    Enclosure::Defined(x)
                } else {
                    resolve(name)
                        .filter(|v| v.is_finite())
                        .map_or(Enclosure::Undefined, |v| {
                            Enclosure::Defined(Interval::exact(v))
                        })
                }
            }
            NodeKind::Negate(child) => match self.enclose(*child, x, resolve, remaining) {
                Enclosure::Defined(v) => Enclosure::Defined(v.negate()),
                other => other,
            },
            NodeKind::Binary(op, a, b) => {
                let a = self.enclose(*a, x, resolve, remaining);
                if matches!(a, Enclosure::Undefined) {
                    return a;
                }
                let b = self.enclose(*b, x, resolve, remaining);
                match (a, b) {
                    (Enclosure::Defined(a), Enclosure::Defined(b)) => binary(*op, a, b),
                    (_, Enclosure::Undefined) => Enclosure::Undefined,
                    _ => Enclosure::Uncertain,
                }
            }
            NodeKind::Call(function, args) => {
                let a = match self.enclose(args[0], x, resolve, remaining) {
                    Enclosure::Defined(a) => a,
                    other => return other,
                };
                match function {
                    Function::If => {
                        if a.is_exact() && a.lo == 0. {
                            self.enclose(args[2], x, resolve, remaining)
                        } else if !a.contains_zero() {
                            self.enclose(args[1], x, resolve, remaining)
                        } else {
                            Enclosure::Uncertain
                        }
                    }
                    Function::Min | Function::Max => {
                        match self.enclose(args[1], x, resolve, remaining) {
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
                    _ => unary(*function, a),
                }
            }
        }
    }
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
    fn semantic_equality_ignores_spans_but_retains_rename_locations() {
        let a = Expr::parse("x+y*x").unwrap();
        let b = Expr::parse("x + y * x").unwrap();
        assert_eq!(a, b);
        assert_ne!(a.variables(), b.variables());
        assert_ne!(a, Expr::parse("x + z * x").unwrap());
        assert_ne!(a, Expr::parse("(x + y) * x").unwrap());
    }
}
