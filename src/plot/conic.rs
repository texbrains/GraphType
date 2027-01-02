//! Analytic planar conics in mathematical coordinate-system units.
//! General coefficients are normalized by the quadratic scale. A stable
//! rank test and cancellation bounds make near-degenerate decisions explicit.
use super::{
    clip::rectangle, parametric::AxisEnclosure, sample_curve, CoordinateSystem, CurveCost,
    PlotSamples, SampleBudget,
};
use crate::{numeric::Continuity, Point};
use std::f64::consts::TAU;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ConicForm {
    General,
    Ellipse,
    Hyperbola,
    Parabola,
}
impl ConicForm {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "conic" => Self::General,
            "ellipse" => Self::Ellipse,
            "hyperbola" => Self::Hyperbola,
            "parabola" => Self::Parabola,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::General => "conic",
            Self::Ellipse => "ellipse",
            Self::Hyperbola => "hyperbola",
            Self::Parabola => "parabola",
        }
    }
    pub fn count(self) -> usize {
        match self {
            Self::General => 6,
            Self::Ellipse | Self::Hyperbola => 5,
            Self::Parabola => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConicClass {
    Ellipse,
    Hyperbola,
    Parabola,
    IntersectingLines,
    ParallelLines,
    DoubleLine,
    Line,
    Point,
    Empty,
    WholePlane,
    Uncertain,
}
impl ConicClass {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ellipse => "ellipse",
            Self::Hyperbola => "hyperbola",
            Self::Parabola => "parabola",
            Self::IntersectingLines => "intersecting_lines",
            Self::ParallelLines => "parallel_lines",
            Self::DoubleLine => "double_line",
            Self::Line => "line",
            Self::Point => "point",
            Self::Empty => "empty",
            Self::WholePlane => "whole_plane",
            Self::Uncertain => "uncertain",
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq)]
enum Locus {
    Ellipse {
        center: Point,
        u: Point,
        v: Point,
    },
    Hyperbola {
        center: Point,
        axis: Point,
        a: f64,
        b: f64,
    },
    Parabola {
        vertex: Point,
        tangent: Point,
        factor: f64,
    },
    Lines {
        first: [Point; 2],
        second: Option<[Point; 2]>,
    },
    Point(Point),
    Empty,
    Unavailable,
}

/// The evaluated analytic object, independent of viewport and samples.
// For general form the exact input polynomial is retained; standard forms
// retain center, semiaxes, rotation or focal parameter without cancellation
// from expanding a translated polynomial.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Conic {
    pub form: ConicForm,
    pub parameters: [f64; 6],
    pub class: ConicClass,
    locus: Locus,
}

fn add(a: Point, b: Point) -> Point {
    (a.0 + b.0, a.1 + b.1)
}
fn sub(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}
fn mul(a: Point, s: f64) -> Point {
    (a.0 * s, a.1 * s)
}
fn dot(a: Point, b: Point) -> f64 {
    a.0.mul_add(b.0, a.1 * b.1)
}
fn perp(a: Point) -> Point {
    (-a.1, a.0)
}
fn unit(a: Point) -> Option<Point> {
    let n = a.0.hypot(a.1);
    (n.is_finite() && n > 0.).then(|| (a.0 / n, a.1 / n))
}
fn finite(p: Point) -> bool {
    p.0.is_finite() && p.1.is_finite()
}
fn diff_products(a: f64, b: f64, c: f64, d: f64) -> f64 {
    let cd = c * d;
    a.mul_add(b, -cd) - c.mul_add(d, -cd)
}
fn exact_zero(terms: [(f64, f64); 3]) -> bool {
    let mut sum = 0.;
    for (a, b) in terms {
        let product = a * b;
        if !product.is_finite() || a.mul_add(b, -product) != 0. {
            return false;
        }
        let next = sum + product;
        let recovered = next - sum;
        let error = (sum - (next - recovered)) + (product - recovered);
        if !next.is_finite() || error != 0. {
            return false;
        }
        sum = next;
    }
    sum == 0.
}
fn reliable(v: f64, magnitude: f64) -> bool {
    v.is_finite() && magnitude.is_finite() && (v == 0. || v.abs() > 64. * f64::EPSILON * magnitude)
}
impl Conic {
    pub fn new(form: ConicForm, parameters: &[f64]) -> Option<Self> {
        if parameters.len() != form.count() || !parameters.iter().all(|v| v.is_finite()) {
            return None;
        }
        let mut saved = [0.; 6];
        saved[..parameters.len()].copy_from_slice(parameters);
        let (class, locus) = if form == ConicForm::General {
            classify(saved)
        } else {
            let center = (saved[0], saved[1]);
            let a = saved[2];
            let theta = if form == ConicForm::Parabola {
                saved[3]
            } else {
                saved[4]
            };
            if theta.abs() > 1e12
                || a == 0.
                || (form != ConicForm::Parabola && (a <= 0. || saved[3] <= 0.))
            {
                return None;
            }
            let (sin, cos) = theta.sin_cos();
            let axis = (cos, sin);
            match form {
                ConicForm::Ellipse => (
                    ConicClass::Ellipse,
                    Locus::Ellipse {
                        center,
                        u: mul(axis, a),
                        v: mul(perp(axis), saved[3]),
                    },
                ),
                ConicForm::Hyperbola => (
                    ConicClass::Hyperbola,
                    Locus::Hyperbola {
                        center,
                        axis,
                        a,
                        b: saved[3],
                    },
                ),
                ConicForm::Parabola => (
                    ConicClass::Parabola,
                    Locus::Parabola {
                        vertex: center,
                        tangent: perp(axis),
                        factor: -0.25 / a,
                    },
                ),
                ConicForm::General => unreachable!(),
            }
        };
        let (class, locus) = if valid_locus(locus) {
            (class, locus)
        } else {
            (ConicClass::Uncertain, Locus::Unavailable)
        };
        Some(Self {
            form,
            parameters: saved,
            class,
            locus,
        })
    }
    pub(crate) fn ellipse_axes(self) -> Option<(Point, Point, Point)> {
        match self.locus {
            Locus::Ellipse { center, u, v } => Some((center, u, v)),
            _ => None,
        }
    }
    pub fn point(self) -> Option<Point> {
        if let Locus::Point(p) = self.locus {
            Some(p)
        } else {
            None
        }
    }
}
fn valid_locus(locus: Locus) -> bool {
    match locus {
        Locus::Ellipse { center, u, v } => {
            finite(center) && finite(u) && finite(v) && u.0.hypot(u.1) > 0. && v.0.hypot(v.1) > 0.
        }
        Locus::Hyperbola { center, axis, a, b } => {
            finite(center) && finite(axis) && a.is_finite() && b.is_finite() && a > 0. && b > 0.
        }
        Locus::Parabola {
            vertex,
            tangent,
            factor,
        } => finite(vertex) && finite(tangent) && factor.is_finite() && factor != 0.,
        Locus::Lines { first, second } => {
            first.into_iter().all(finite) && second.is_none_or(|p| p.into_iter().all(finite))
        }
        Locus::Point(p) => finite(p),
        _ => true,
    }
}
fn unavailable() -> (ConicClass, Locus) {
    (ConicClass::Uncertain, Locus::Unavailable)
}
fn classify([a, b, c, d, e, f]: [f64; 6]) -> (ConicClass, Locus) {
    let q = a.abs().max(b.abs()).max(c.abs());
    if q == 0. {
        let scale = d.abs().max(e.abs());
        if scale == 0. {
            return if f == 0. {
                (ConicClass::WholePlane, Locus::Unavailable)
            } else {
                (ConicClass::Empty, Locus::Empty)
            };
        }
        let normal = (d / scale, e / scale);
        let n = normal.0.hypot(normal.1);
        let Some(axis) = unit(normal) else {
            return unavailable();
        };
        let p = mul(axis, -(f / scale) / n);
        return (
            ConicClass::Line,
            Locus::Lines {
                first: [p, perp(axis)],
                second: None,
            },
        );
    }
    // A power-of-two normalization preserves the represented polynomial;
    // an arbitrary divisor could destroy an exact rank-one relation.
    let q = f64::from_bits(q.to_bits() & 0x7ff0_0000_0000_0000).max(f64::MIN_POSITIVE);
    let input = [a, b, c, d, e, f];
    let normalized = input.map(|v| v / q);
    if normalized
        .iter()
        .zip(input)
        .any(|(v, original)| !v.is_finite() || *v * q != original)
    {
        return unavailable();
    }
    let [a, b2, c, d, e, f] = normalized;
    let b = b2 * 0.5;
    if b * 2. != b2 {
        return unavailable();
    }
    // A product rounded into the subnormal range may turn a nonzero
    // determinant into zero. Do not infer rank from that arithmetic.
    if (a != 0. && c != 0. && (a * c).abs() < f64::MIN_POSITIVE)
        || (b != 0. && b * b < f64::MIN_POSITIVE)
    {
        return unavailable();
    }
    let det = diff_products(a, c, b, b);
    if !reliable(det, (a * c).abs() + b * b) {
        return unavailable();
    }
    if det == 0. {
        // Rank-one Q. Use an actual row of Q (not a rounded eigensystem)
        // for the null-direction test and discriminant.
        let (row, diag, linear) = if a.abs() >= c.abs() {
            ((a, b), a, d)
        } else {
            ((b, c), c, e)
        };
        let Some(axis) = unit(row) else {
            return unavailable();
        };
        let n = row.0.hypot(row.1);
        let cross = diff_products(row.0, e, row.1, d);
        if !reliable(cross, (row.0 * e).abs() + (row.1 * d).abs()) {
            return unavailable();
        }
        let du = dot(axis, (d, e));
        let lambda = a + c;
        if lambda == 0. {
            return unavailable();
        }
        let u0 = -(du * 0.5) / lambda;
        if cross == 0. {
            if (linear != 0. && linear * linear < f64::MIN_POSITIVE)
                || (f != 0. && (4. * diag * f).abs() < f64::MIN_POSITIVE)
            {
                return unavailable();
            }
            let disc = diff_products(linear, linear, 4. * diag, f);
            if !reliable(disc, linear * linear + (4. * diag * f).abs()) {
                return unavailable();
            }
            if disc < 0. {
                return (ConicClass::Empty, Locus::Empty);
            }
            let v = perp(axis);
            if disc == 0. {
                return (
                    ConicClass::DoubleLine,
                    Locus::Lines {
                        first: [mul(axis, u0), v],
                        second: None,
                    },
                );
            }
            let half = (disc.sqrt() / (2. * diag.abs()))
                * if a.abs() >= c.abs() {
                    axis.0.abs()
                } else {
                    axis.1.abs()
                };
            return (
                ConicClass::ParallelLines,
                Locus::Lines {
                    first: [mul(axis, u0 - half), v],
                    second: Some([mul(axis, u0 + half), v]),
                },
            );
        }
        let dv = cross / n;
        let v0 = -(f + (du * 0.5) * u0) / dv;
        let vertex = add(mul(axis, u0), mul(perp(axis), v0));
        return (
            ConicClass::Parabola,
            Locus::Parabola {
                vertex,
                tangent: axis,
                factor: -lambda / dv,
            },
        );
    }
    let center = (
        diff_products(b, e, c, d) / (2. * det),
        diff_products(b, d, a, e) / (2. * det),
    );
    if !finite(center) {
        return unavailable();
    }
    let shift = (d * 0.5).mul_add(center.0, (e * 0.5).mul_add(center.1, f));
    let magnitude = f.abs() + (0.5 * d * center.0).abs() + (0.5 * e * center.1).abs();
    if !reliable(shift, magnitude) {
        return unavailable();
    }
    // A rounded zero in a cancellation is not proof of a singular conic.
    // Confirm the center and translated constant with exact elementary
    // operations; otherwise preserve an explicit uncertain state.
    if shift == 0.
        && !(exact_zero([(2. * a, center.0), (2. * b, center.1), (d, 1.)])
            && exact_zero([(2. * b, center.0), (2. * c, center.1), (e, 1.)])
            && exact_zero([(d * 0.5, center.0), (e * 0.5, center.1), (f, 1.)]))
    {
        return unavailable();
    }
    let mid = (a + c) * 0.5;
    let radius = ((a - c) * 0.5).hypot(b);
    let (positive, negative) = if mid >= 0. {
        let l = mid + radius;
        (l, det / l)
    } else {
        let l = mid - radius;
        (det / l, l)
    };
    let theta = 0.5 * (2. * b).atan2(a - c);
    let (sin, cos) = theta.sin_cos();
    let u = (cos, sin);
    let v = perp(u);
    if det > 0. {
        if shift == 0. {
            return (ConicClass::Point, Locus::Point(center));
        }
        let r1 = -shift / positive;
        let r2 = -shift / negative;
        if r1 < 0. || r2 < 0. {
            return (ConicClass::Empty, Locus::Empty);
        }
        return (
            ConicClass::Ellipse,
            Locus::Ellipse {
                center,
                u: mul(u, r1.sqrt()),
                v: mul(v, r2.sqrt()),
            },
        );
    }
    if shift == 0. {
        // +/- directions from the null cone in the orthogonal eigenbasis.
        let Some(w1) = unit(add(
            mul(u, negative.abs().sqrt()),
            mul(v, positive.abs().sqrt()),
        )) else {
            return unavailable();
        };
        let Some(w2) = unit(sub(
            mul(u, negative.abs().sqrt()),
            mul(v, positive.abs().sqrt()),
        )) else {
            return unavailable();
        };
        return (
            ConicClass::IntersectingLines,
            Locus::Lines {
                first: [center, w1],
                second: Some([center, w2]),
            },
        );
    }
    let (axis, p, q) = if -shift / positive > 0. {
        (u, -shift / positive, shift / negative)
    } else {
        (v, -shift / negative, shift / positive)
    };
    (
        ConicClass::Hyperbola,
        Locus::Hyperbola {
            center,
            axis,
            a: p.sqrt(),
            b: q.sqrt(),
        },
    )
}

fn rect(c: CoordinateSystem) -> [[f64; 2]; 2] {
    [c.x_range, c.y_range]
}
fn project_range(c: CoordinateSystem, center: Point, axis: Point) -> Option<[f64; 2]> {
    let pts = [
        (c.x_range[0], c.y_range[0]),
        (c.x_range[0], c.y_range[1]),
        (c.x_range[1], c.y_range[0]),
        (c.x_range[1], c.y_range[1]),
    ];
    let p = pts.map(|p| dot(sub(p, center), axis));
    p.iter().all(|v| v.is_finite()).then(|| {
        [
            p.into_iter().fold(f64::INFINITY, f64::min),
            p.into_iter().fold(f64::NEG_INFINITY, f64::max),
        ]
    })
}
fn bounds(a: f64, b: f64) -> [f64; 2] {
    [a.min(b), a.max(b)]
}
fn sq_range([a, b]: [f64; 2]) -> [f64; 2] {
    let hi = a.abs().max(b.abs());
    let lo = if a <= 0. && b >= 0. {
        0.
    } else {
        a.abs().min(b.abs())
    };
    [lo * lo, hi * hi]
}
fn linear_range([a, b]: [f64; 2], coefficient: f64) -> [f64; 2] {
    bounds(a * coefficient, b * coefficient)
}
fn sum_range(c: f64, a: [f64; 2], b: [f64; 2]) -> AxisEnclosure {
    let lo = c + a[0] + b[0];
    let hi = c + a[1] + b[1];
    let err =
        64. * f64::EPSILON * (c.abs() + a[0].abs().max(a[1].abs()) + b[0].abs().max(b[1].abs()));
    let lo = (lo - err).next_down();
    let hi = (hi + err).next_up();
    if lo.is_finite() && hi.is_finite() {
        (Continuity::Continuous, Some([lo, hi]))
    } else {
        (Continuity::Uncertain, None)
    }
}
fn trig_range(c: f64, u: f64, v: f64, [a, b]: [f64; 2]) -> AxisEnclosure {
    let f = |t: f64| c + u * t.cos() + v * t.sin();
    let mut r = bounds(f(a), f(b));
    let phi = v.atan2(u);
    let amp = u.hypot(v);
    let has = |p: f64| ((a - p - 1e-13) / TAU).ceil() <= ((b - p + 1e-13) / TAU).floor();
    if has(phi) {
        r[1] = c + amp;
    }
    if has(phi + std::f64::consts::PI) {
        r[0] = c - amp;
    }
    let err = 64. * f64::EPSILON * (c.abs() + amp);
    let [lo, hi] = [(r[0] - err).next_down(), (r[1] + err).next_up()];
    if lo.is_finite() && hi.is_finite() {
        (Continuity::Continuous, Some([lo, hi]))
    } else {
        (Continuity::Uncertain, None)
    }
}
fn merge(result: &mut PlotSamples, mut other: PlotSamples) {
    result.strokes.append(&mut other.strokes);
    result.defined |= other.defined;
    result.undefined |= other.undefined;
    result.uncertain |= other.uncertain;
    result.uncertain_width += other.uncertain_width;
    result.evaluations += other.evaluations;
    result.work += other.work;
    result.exhausted |= other.exhausted
        || result.evaluations > super::budget::CURVE_EVALUATIONS
        || result.work > super::budget::CURVE_WORK;
}

/// Analytic branches are sampled and clipped, never recovered from a contour
/// image. Degenerate lines are clipped directly. A point is a separate marker.
pub(crate) fn sample_conic(
    c: CoordinateSystem,
    conic: Conic,
    size: Point,
    budget: &mut SampleBudget,
) -> PlotSamples {
    let mut result = PlotSamples {
        defined: true,
        ..Default::default()
    };
    let cost = || CurveCost {
        evaluations: 1,
        work: 12,
    };
    match conic.locus {
        Locus::Empty => {}
        Locus::Unavailable => {
            result.uncertain = true;
            result.uncertain_width = size.0.max(size.1);
        }
        Locus::Point(p) => {
            if (c.x_range[0]..=c.x_range[1]).contains(&p.0)
                && (c.y_range[0]..=c.y_range[1]).contains(&p.1)
            {
                result.point = Some(p);
            }
        }
        Locus::Lines { first, second } => {
            for [center, axis] in std::iter::once(first).chain(second) {
                if !budget.reserve(1, 12) {
                    result.exhausted = true;
                    break;
                }
                result.evaluations += 1;
                result.work += 12;
                if let Some([lo, hi]) = project_range(c, center, axis) {
                    if let Some([a, b]) = rectangle(
                        add(center, mul(axis, lo)),
                        add(center, mul(axis, hi)),
                        rect(c),
                    ) {
                        if a != b {
                            result.strokes.push(vec![a, b]);
                        }
                    }
                } else {
                    result.uncertain = true;
                    result.uncertain_width = size.0.max(size.1);
                }
            }
        }
        Locus::Ellipse { center, u, v } => merge(
            &mut result,
            sample_curve(
                c,
                [0., TAU],
                size,
                budget,
                cost(),
                |t| {
                    let t = if t == TAU { 0. } else { t };
                    Some(add(center, add(mul(u, t.cos()), mul(v, t.sin()))))
                },
                |r| {
                    [
                        trig_range(center.0, u.0, v.0, r),
                        trig_range(center.1, u.1, v.1, r),
                    ]
                },
            ),
        ),
        Locus::Hyperbola { center, axis, a, b } => {
            let v = perp(axis);
            if let Some(domain) = project_range(c, center, v) {
                for sign in [-1., 1.] {
                    let u = mul(axis, sign * a);
                    let value = |t: f64| 1_f64.hypot(t / b);
                    let before = (budget.remaining, budget.work_remaining);
                    let mut branch_budget = SampleBudget {
                        remaining: before.0.min(
                            super::budget::CURVE_EVALUATIONS.saturating_sub(result.evaluations),
                        ),
                        work_remaining: before
                            .1
                            .min(super::budget::CURVE_WORK.saturating_sub(result.work)),
                    };
                    let allocation = (branch_budget.remaining, branch_budget.work_remaining);
                    let branch = sample_curve(
                        c,
                        domain,
                        size,
                        &mut branch_budget,
                        cost(),
                        |t| Some(add(center, add(mul(u, value(t)), mul(v, t)))),
                        |r| {
                            let [lo, hi] = r;
                            let low = if lo <= 0. && hi >= 0. {
                                1.
                            } else {
                                value(lo).min(value(hi))
                            };
                            let high = value(lo).max(value(hi));
                            let a = [low, high];
                            [
                                sum_range(center.0, linear_range(a, u.0), linear_range(r, v.0)),
                                sum_range(center.1, linear_range(a, u.1), linear_range(r, v.1)),
                            ]
                        },
                    );
                    budget.remaining -= allocation.0 - branch_budget.remaining;
                    budget.work_remaining -= allocation.1 - branch_budget.work_remaining;
                    merge(&mut result, branch);
                    if result.exhausted {
                        break;
                    }
                }
            } else {
                result.uncertain = true;
                result.uncertain_width = size.0.max(size.1);
            }
        }
        Locus::Parabola {
            vertex,
            tangent,
            factor,
        } => {
            let axis = mul(perp(tangent), factor);
            if let Some(domain) = project_range(c, vertex, tangent) {
                merge(
                    &mut result,
                    sample_curve(
                        c,
                        domain,
                        size,
                        budget,
                        cost(),
                        |t| Some(add(vertex, add(mul(tangent, t), mul(axis, t * t)))),
                        |r| {
                            let s = sq_range(r);
                            [
                                sum_range(
                                    vertex.0,
                                    linear_range(r, tangent.0),
                                    linear_range(s, axis.0),
                                ),
                                sum_range(
                                    vertex.1,
                                    linear_range(r, tangent.1),
                                    linear_range(s, axis.1),
                                ),
                            ]
                        },
                    ),
                );
            } else {
                result.uncertain = true;
                result.uncertain_width = size.0.max(size.1);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn polynomial_rank_and_degenerate_classes() {
        use ConicClass::*;
        for (coefficients, class) in [
            ([1., 0., 1., 0., 0., -4.], Ellipse),
            ([1., 0., -1., 0., 0., -1.], Hyperbola),
            ([0., 0., 1., -4., 0., 0.], Parabola),
            ([1., 2., 1., 0., 0., -2.], ParallelLines),
            ([1., 2., 1., -2., -2., 1.], DoubleLine),
            ([1., 0., -1., 0., 0., 0.], IntersectingLines),
            ([1., 0., 1., -2., -4., 5.], Point),
            ([1., 0., 1., 0., 0., 1.], Empty),
            ([0., 0., 0., 1., 2., -3.], Line),
            ([0., 0., 0., 0., 0., 0.], WholePlane),
            ([1., 2., 1. + 1e-15, 0., 0., -1.], Uncertain),
            ([1., 1e-180, 0., 0., 0., -1.], Uncertain),
        ] {
            let conic = Conic::new(ConicForm::General, &coefficients).unwrap();
            assert_eq!(conic.class, class, "{coefficients:?}");
            let scaled = coefficients.map(|v| v * 2_f64.powi(400));
            assert_eq!(
                Conic::new(ConicForm::General, &scaled).unwrap().class,
                class
            );
        }
    }

    #[test]
    fn analytic_strokes_satisfy_polynomial_and_keep_components_separate() {
        let c = CoordinateSystem::new((0., 0.), [-5., 5.], [-5., 5.], [1., 1.]).unwrap();
        for q in [
            [3., 2., 2., -2., 2., -4.],
            [1., 0., -1., 0., 0., -1.],
            [1., 2., 1., 0., 0., -2.],
            [1., 0., -1., 0., 0., 0.],
            [1., 2., 1., -2., -2., 1.],
            [0., 0., 1., -4., 0., 0.],
        ] {
            let conic = Conic::new(ConicForm::General, &q).unwrap();
            let s = sample_conic(c, conic, (800., 800.), &mut SampleBudget::new());
            assert!(
                !s.exhausted && !s.uncertain && !s.strokes.is_empty(),
                "{q:?} {s:?}"
            );
            // Clipped endpoints are chord intersections rather than exact
            // points on the locus; verify all interior analytic probes.
            for (x, y) in s
                .strokes
                .iter()
                .flatten()
                .copied()
                .filter(|(x, y)| x.abs() < 4.999 && y.abs() < 4.999)
            {
                let residual =
                    q[0] * x * x + q[1] * x * y + q[2] * y * y + q[3] * x + q[4] * y + q[5];
                assert!(residual.abs() < 1e-10, "{q:?}: {x}, {y}: {residual}");
            }
            if matches!(
                conic.class,
                ConicClass::ParallelLines | ConicClass::IntersectingLines | ConicClass::Hyperbola
            ) {
                assert_eq!(s.strokes.len(), 2);
            }
        }
        let conic = Conic::new(ConicForm::Ellipse, &[8192., 8193., 2., 1., 0.7]).unwrap();
        assert_eq!(conic.class, ConicClass::Ellipse);
        assert!(Conic::new(ConicForm::Ellipse, &[0., 0., 0., 1., 0.]).is_none());
        assert!(Conic::new(ConicForm::Parabola, &[0., 0., 0., 0.]).is_none());
    }
}
