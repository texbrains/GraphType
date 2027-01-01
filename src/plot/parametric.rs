//! Bounded adaptive 2D curves on a parameter interval. Each accepted chord
//! passes both coordinate guards and the same projected error target as a
//! function graph. No assumption of monotonic x or periodic endpoint closure.
use super::{
    budget::{CURVE_EVALUATIONS, CURVE_WORK},
    clip::{interpolate, rectangle},
    sampling::{DEVIATION, MAX_DEPTH},
    CoordinateSystem, PlotSamples, SampleBudget,
};
use crate::{numeric::Continuity, Point};

pub(crate) type AxisEnclosure = (Continuity, Option<[f64; 2]>);

#[derive(Clone, Copy)]
struct Probe {
    t: f64,
    point: Option<Point>,
}

pub(crate) struct CurveCost {
    pub evaluations: usize,
    pub work: usize,
}

struct Sampler<'a, F, G> {
    eval: F,
    enclose: G,
    budget: &'a mut SampleBudget,
    result: PlotSamples,
    ranges: [[f64; 2]; 2],
    size: [f64; 2],
    domain_span: f64,
    cost: CurveCost,
    join: bool,
}

impl<F: Fn(f64) -> Option<Point>, G: Fn([f64; 2]) -> [AxisEnclosure; 2]> Sampler<'_, F, G> {
    fn charge(&mut self, evaluations: usize) -> bool {
        if self.result.evaluations.saturating_add(evaluations) > CURVE_EVALUATIONS
            || self.result.work.saturating_add(self.cost.work) > CURVE_WORK
            || !self.budget.reserve(evaluations, self.cost.work)
        {
            self.result.exhausted = true;
            self.join = false;
            return false;
        }
        self.result.evaluations += evaluations;
        self.result.work += self.cost.work;
        true
    }

    fn probe(&mut self, t: f64) -> Probe {
        if !self.charge(self.cost.evaluations) {
            return Probe { t, point: None };
        }
        let point = (self.eval)(t).filter(|p| p.0.is_finite() && p.1.is_finite());
        self.result.undefined |= point.is_none();
        self.result.defined |= point.is_some();
        Probe { t, point }
    }

    fn accept(&mut self, a: Point, b: Point) {
        let Some([start, end]) = rectangle(a, b, self.ranges) else {
            self.join = false;
            return;
        };
        // Even coincident boundary intersections must not bridge an offscreen
        // visit or a discontinuity. Continue only at a genuine shared sample.
        if self.join && start == a {
            if let Some(path) = self.result.strokes.last_mut() {
                if path.last() == Some(&start) {
                    path.push(end);
                    self.join = end == b;
                    return;
                }
            }
        }
        self.result.strokes.push(vec![start, end]);
        self.join = end == b;
    }

    fn projected(&self, axis: usize, distance: f64) -> f64 {
        (distance / (self.ranges[axis][1] - self.ranges[axis][0])).abs() * self.size[axis]
    }

    fn outside(&self, (x, y): Point) -> bool {
        !((self.ranges[0][0]..=self.ranges[0][1]).contains(&x)
            && (self.ranges[1][0]..=self.ranges[1][1]).contains(&y))
    }

    fn visit(&mut self, a: Probe, m: Probe, b: Probe, depth: u8) {
        if self.result.exhausted || !self.charge(0) {
            self.join = false;
            return;
        }
        let guards = (self.enclose)([a.t, b.t]);
        if guards
            .iter()
            .any(|(status, _)| *status == Continuity::Undefined)
        {
            self.result.undefined = true;
            self.join = false;
            return;
        }
        if guards
            .iter()
            .zip(self.ranges)
            .any(|((status, enclosure), [lo, hi])| {
                *status == Continuity::Continuous
                    && enclosure.is_some_and(|[a, b]| b < lo || a > hi)
            })
        {
            self.join = false;
            return;
        }
        let q1 = self.probe(a.t.midpoint(m.t));
        let q3 = self.probe(m.t.midpoint(b.t));
        if self.result.exhausted {
            return;
        }
        let probes = [a, q1, m, q3, b];
        let continuous = guards.iter().all(|(s, _)| *s == Continuity::Continuous);
        if let [Some(p0), Some(p1), Some(p2), Some(p3), Some(p4)] = probes.map(|p| p.point) {
            let points = [p0, p1, p2, p3, p4];
            let mut errors = [0.; 2];
            let enclosed = (0..2).all(|axis| {
                let values = points.map(|(x, y)| if axis == 0 { x } else { y });
                let minimum = values.into_iter().fold(f64::INFINITY, f64::min);
                let maximum = values.into_iter().fold(f64::NEG_INFINITY, f64::max);
                errors[axis] = values[1..4]
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| {
                        self.projected(
                            axis,
                            v - interpolate(values[0], values[4], (i + 1) as f64 / 4.),
                        )
                    })
                    .fold(0., f64::max);
                guards[axis].1.is_some_and(|[lo, hi]| {
                    self.projected(axis, (minimum - lo).max(0.)) <= DEVIATION
                        && self.projected(axis, (hi - maximum).max(0.)) <= DEVIATION
                })
            });
            // Both coordinate errors contribute to the projected chord error.
            let deviation = errors[0].hypot(errors[1]);
            if continuous && enclosed && deviation.is_finite() && deviation <= DEVIATION {
                self.accept(p0, p4);
                return;
            }
        }
        if depth >= MAX_DEPTH || a.t == q1.t || m.t == q1.t || m.t == q3.t || b.t == q3.t {
            // The parameter interval cannot be refined further. Never bridge
            // it. Bound accumulated unresolved duration in projected units;
            // when an enclosure exists also account for its projected extent.
            let span = (b.t - a.t).abs() / self.domain_span * self.size[0].max(self.size[1]);
            let all_outside = probes
                .iter()
                .all(|p| p.point.is_none_or(|p| self.outside(p)));
            let domain_edge = probes.iter().any(|p| p.point.is_none());
            if span < 0.1 && (all_outside || domain_edge) && !continuous {
                self.result.undefined = true;
            } else {
                self.result.uncertain = true;
                let extent = if continuous {
                    guards
                        .iter()
                        .enumerate()
                        .filter_map(|(axis, (_, bounds))| {
                            bounds.map(|[lo, hi]| self.projected(axis, hi - lo))
                        })
                        .fold(0., f64::max)
                } else {
                    0.
                };
                self.result.uncertain_width += span.max(extent);
            }
            self.join = false;
            return;
        }
        self.visit(a, q1, m, depth + 1);
        self.visit(m, q3, b, depth + 1);
    }
}

/// Sample a parameter interval (not a mathematical x range). The output is
/// clipped to both coordinate ranges, retaining separate open strokes.
pub(crate) fn sample_curve(
    coordinates: CoordinateSystem,
    domain: [f64; 2],
    projected_size: Point,
    budget: &mut SampleBudget,
    cost: CurveCost,
    eval: impl Fn(f64) -> Option<Point>,
    enclose: impl Fn([f64; 2]) -> [AxisEnclosure; 2],
) -> PlotSamples {
    let [lo, hi] = domain;
    let span = hi - lo;
    let size = [projected_size.0, projected_size.1];
    if !span.is_finite() || span <= 0. || !size.into_iter().all(|v| v.is_finite() && v > 0.) {
        return PlotSamples::default();
    }
    let mut sampler = Sampler {
        eval,
        enclose,
        budget,
        result: PlotSamples::default(),
        ranges: [coordinates.x_range, coordinates.y_range],
        size,
        domain_span: span,
        cost,
        join: false,
    };
    let cells = (size[0].max(size[1]) / 4.).ceil().clamp(32., 512.) as usize;
    let mut a = sampler.probe(lo);
    for i in 1..=cells {
        let t = if i == cells {
            hi
        } else {
            interpolate(lo, hi, i as f64 / cells as f64)
        };
        if t <= a.t {
            continue;
        }
        let b = sampler.probe(t);
        let mid = sampler.probe(a.t.midpoint(t));
        sampler.visit(a, mid, b, 0);
        if sampler.result.exhausted {
            break;
        }
        a = b;
    }
    sampler.result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numeric::{polar_enclosure, Expr};
    use std::f64::consts::{PI, TAU};

    fn coordinates() -> CoordinateSystem {
        CoordinateSystem::new((0., 0.), [-3., 3.], [-3., 3.], [1., 1.]).unwrap()
    }
    fn two_axes(x: &str, y: &str, domain: [f64; 2], size: Point) -> PlotSamples {
        let x = Expr::parse(x).unwrap();
        let y = Expr::parse(y).unwrap();
        sample_curve(
            coordinates(),
            domain,
            size,
            &mut SampleBudget::new(),
            CurveCost {
                evaluations: 2,
                work: x.node_count() + y.node_count(),
            },
            |t| {
                Some((
                    x.eval_local("t", t, |_| None).ok()?,
                    y.eval_local("t", t, |_| None).ok()?,
                ))
            },
            |range| {
                [
                    x.enclosure_on_local("t", range, |_| None),
                    y.enclosure_on_local("t", range, |_| None),
                ]
            },
        )
    }

    #[test]
    fn nonmonotonic_ellipse_retains_parameter_order_and_no_artificial_seam() {
        let p = two_axes("2*cos(t)", "sin(t)", [0., TAU], (600., 600.));
        assert!(!p.exhausted && !p.uncertain, "{p:?}");
        assert_eq!(p.strokes.len(), 1);
        let points = &p.strokes[0];
        assert_eq!(points[0], (2., 0.));
        assert!(points.iter().any(|p| p.0 < -1.99));
        assert!(points.iter().any(|p| p.1 < -0.99));
        assert!(points
            .iter()
            .all(|&(x, y)| ((x / 2.).powi(2) + y * y - 1.).abs() < 1e-10));
        let quarter = two_axes("cos(t)", "sin(t)", [0., PI / 2.], (600., 600.));
        assert_eq!(quarter.strokes.len(), 1);
        assert_eq!(quarter.strokes[0].first(), Some(&(1., 0.)));
        let last = quarter.strokes[0].last().unwrap();
        assert!(last.0.abs() < 1e-12 && (last.1 - 1.).abs() < 1e-12);
        assert!(quarter.strokes[0]
            .windows(2)
            .all(|w| (w[0].0 - w[1].0).hypot(w[0].1 - w[1].1) < 0.1));
    }

    #[test]
    fn clipping_and_discontinuities_never_join_in_2d() {
        let clipped = two_axes("5*cos(t)", "2*sin(t)", [0., TAU], (600., 600.));
        assert!(!clipped.exhausted && !clipped.uncertain);
        assert_eq!(clipped.strokes.len(), 2);
        assert!(clipped
            .strokes
            .iter()
            .flatten()
            .all(|&(x, y)| x.abs() <= 3. && y.abs() <= 3.));
        let pole = two_axes("1/(t-0.123456789)", "t", [-2., 2.], (600., 600.));
        assert!(!pole.exhausted, "{pole:?}");
        assert!(pole.strokes.len() >= 2);
        assert!(pole
            .strokes
            .iter()
            .all(|s| s.iter().all(|p| p.0 < 0.) || s.iter().all(|p| p.0 > 0.)));
        let jump = two_axes("if(t<0,-1,1)", "t", [-2., 2.], (600., 600.));
        assert!(jump.uncertain && !jump.exhausted);
        assert!(jump
            .strokes
            .iter()
            .all(|s| s.iter().all(|p| p.0 == -1.) || s.iter().all(|p| p.0 == 1.)));
    }

    #[test]
    fn negative_polar_radius_has_correct_cartesian_position() {
        let r = Expr::parse("-2").unwrap();
        let p = sample_curve(
            coordinates(),
            [0., PI / 2.],
            (600., 600.),
            &mut SampleBudget::new(),
            CurveCost {
                evaluations: 1,
                work: r.node_count() + 4,
            },
            |t| {
                let radius = r.eval_local("theta", t, |_| None).ok()?;
                let (sin, cos) = t.sin_cos();
                Some((radius * cos, radius * sin))
            },
            |range| {
                let (status, r) = r.enclosure_on_local("theta", range, |_| None);
                let [x, y] = polar_enclosure(r.unwrap(), range).unwrap();
                [(status, Some(x)), (status, Some(y))]
            },
        );
        assert_eq!(p.strokes.len(), 1);
        assert!(!p.exhausted && !p.uncertain);
        let points = &p.strokes[0];
        assert_eq!(points[0], (-2., -0.));
        assert!(points
            .iter()
            .all(|&(x, y)| x <= 1e-12 && y <= 1e-12 && (x.hypot(y) - 2.).abs() < 1e-10));
    }

    #[test]
    fn two_axis_aliasing_and_work_caps() {
        // 150 base cells and 4 quarter subintervals per cell; x probes
        // alone appear constant. The interval guard forces refinement.
        let aliased = two_axes("sin(600*pi*t)", "cos(600*pi*t)", [0., 2.], (600., 600.));
        assert!(aliased.exhausted || aliased.strokes.iter().flatten().any(|p| p.0.abs() > 0.5));
        assert!(aliased.evaluations <= CURVE_EVALUATIONS && aliased.work <= CURVE_WORK);
        let mut budget = SampleBudget {
            remaining: 100,
            work_remaining: 10_000,
        };
        let p = sample_curve(
            coordinates(),
            [0., 1.],
            (600., 600.),
            &mut budget,
            CurveCost {
                evaluations: 2,
                work: 20,
            },
            |t| Some((t.sin(), t.cos())),
            |_| [(Continuity::Continuous, Some([-1., 1.])); 2],
        );
        assert!(p.exhausted && p.evaluations <= 100 && p.work <= 10_000);
    }
}
