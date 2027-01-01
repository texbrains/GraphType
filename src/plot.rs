//! Coordinate mapping and bounded adaptive math-domain sampling.
//! Finite probes cannot prove continuity of arbitrary expressions: uncertain
//! intervals are omitted, never joined across a detected jump or undefined value.
use crate::{numeric::Continuity, Point};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoordinateSystem {
    pub origin: Point,
    pub x_range: [f64; 2],
    pub y_range: [f64; 2],
    pub scale: [f64; 2],
}

impl CoordinateSystem {
    pub fn new(
        origin: Point,
        x_range: [f64; 2],
        y_range: [f64; 2],
        scale: [f64; 2],
    ) -> Option<Self> {
        let cx = Self {
            origin,
            x_range,
            y_range,
            scale,
        };
        if ![
            origin.0, origin.1, x_range[0], x_range[1], y_range[0], y_range[1],
        ]
        .into_iter()
        .all(f64::is_finite)
            || !scale.into_iter().all(|v| v.is_finite() && v > 0.)
            || ![x_range, y_range]
                .into_iter()
                .all(|[a, b]| a < b && (b - a).is_finite())
        {
            return None;
        }
        let [a, b] = cx.corners();
        let spans = [b.0 - a.0, b.1 - a.1];
        if ![a.0, a.1, b.0, b.1].into_iter().all(f64::is_finite)
            || !spans.into_iter().all(|d| d.is_finite() && d > 0.)
        {
            return None;
        }
        Some(cx)
    }

    pub fn map(&self, (x, y): Point) -> Point {
        (
            x.mul_add(self.scale[0], self.origin.0),
            y.mul_add(self.scale[1], self.origin.1),
        )
    }

    pub fn corners(&self) -> [Point; 2] {
        [
            self.map((self.x_range[0], self.y_range[0])),
            self.map((self.x_range[1], self.y_range[1])),
        ]
    }
}

pub(crate) const CURVE_EVALUATIONS: usize = 32_768;
pub(crate) const FRAME_EVALUATIONS: usize = 200_000;
const CURVE_WORK: usize = 1_000_000;
const FRAME_WORK: usize = 4_000_000;
const MAX_DEPTH: u8 = 18;
// Error is measured in canonical page units; viewport zoom is independent.
const DEVIATION: f64 = 0.22;

pub(crate) struct SampleBudget {
    remaining: usize,
    work_remaining: usize,
}

impl SampleBudget {
    pub(crate) fn new() -> Self {
        Self {
            remaining: FRAME_EVALUATIONS,
            work_remaining: FRAME_WORK,
        }
    }

    // Reserve the same budget on cache hits so incremental and cold builds
    // have the same deterministic resource limit and output completeness.
    pub(crate) fn reserve(&mut self, evaluations: usize, work: usize) -> bool {
        if evaluations > self.remaining || work > self.work_remaining {
            return false;
        }
        self.remaining -= evaluations;
        self.work_remaining -= work;
        true
    }
}

#[derive(Default, Debug)]
pub(crate) struct PlotSamples {
    pub strokes: Vec<Vec<Point>>,
    pub undefined: bool,
    pub defined: bool,
    pub uncertain: bool,
    pub uncertain_width: f64,
    pub exhausted: bool,
    pub evaluations: usize,
    pub work: usize,
}

#[derive(Clone, Copy)]
struct Probe {
    x: f64,
    y: Option<f64>,
}

struct Sampler<'a, F, G> {
    eval: F,
    continuity: G,
    budget: &'a mut SampleBudget,
    result: PlotSamples,
    range: [f64; 2],
    height: f64,
    width: f64,
    x_span: f64,
    cost: usize,
    join: bool,
}

// Weighted interpolation avoids overflowing b-a near the extreme f64 range.
fn interpolate(a: f64, b: f64, t: f64) -> f64 {
    a * (1. - t) + b * t
}

// Clip in mathematical y, not by clamping endpoint values (which would
// produce a false horizontal run along the viewport boundary).
fn clip(a: Point, b: Point, [lo, hi]: [f64; 2]) -> Option<[Point; 2]> {
    if (a.1 < lo && b.1 < lo) || (a.1 > hi && b.1 > hi) {
        return None;
    }
    let boundary = |p: Point, q: Point, limit: f64| {
        let mag = p.1.abs().max(q.1.abs()).max(limit.abs());
        let t = ((limit / mag - p.1 / mag) / (q.1 / mag - p.1 / mag)).clamp(0., 1.);
        (interpolate(p.0, q.0, t), limit)
    };
    let left = if a.1 < lo {
        boundary(a, b, lo)
    } else if a.1 > hi {
        boundary(a, b, hi)
    } else {
        a
    };
    let right = if b.1 < lo {
        boundary(b, a, lo)
    } else if b.1 > hi {
        boundary(b, a, hi)
    } else {
        b
    };
    (left != right
        && [left.0, left.1, right.0, right.1]
            .into_iter()
            .all(f64::is_finite))
    .then_some([left, right])
}

impl<F: Fn(f64) -> Option<f64>, G: Fn([f64; 2]) -> (Continuity, Option<[f64; 2]>)>
    Sampler<'_, F, G>
{
    fn probe(&mut self, x: f64) -> Probe {
        if self.result.evaluations == CURVE_EVALUATIONS
            || self.result.work.saturating_add(self.cost) > CURVE_WORK
            || !self.budget.reserve(1, self.cost)
        {
            self.result.exhausted = true;
            return Probe { x, y: None };
        }
        self.result.evaluations += 1;
        self.result.work += self.cost;
        let y = (self.eval)(x).filter(|y| y.is_finite());
        self.result.undefined |= y.is_none();
        self.result.defined |= y.is_some();
        Probe { x, y }
    }
    fn break_path(&mut self) {
        self.join = false;
    }
    fn accept(&mut self, a: Point, b: Point) {
        let Some([a, b]) = clip(a, b, self.range) else {
            self.break_path();
            return;
        };
        if self.join {
            if let Some(path) = self.result.strokes.last_mut() {
                if path.last() == Some(&a) {
                    path.push(b);
                    return;
                }
            }
        }
        self.result.strokes.push(vec![a, b]);
        self.join = true;
    }
    fn deviation(&self, a: f64, b: f64, value: f64, t: f64) -> f64 {
        let expected = interpolate(a, b, t);
        if expected == value {
            return 0.;
        }
        ((value - expected) / (self.range[1] - self.range[0])).abs() * self.height
    }
    fn visit(&mut self, a: Probe, m: Probe, b: Probe, depth: u8) {
        if self.result.exhausted {
            self.break_path();
            return;
        }
        if self.result.work.saturating_add(self.cost) > CURVE_WORK
            || !self.budget.reserve(0, self.cost)
        {
            self.result.exhausted = true;
            self.break_path();
            return;
        }
        self.result.work += self.cost;
        let (continuity, enclosure) = (self.continuity)([a.x, b.x]);
        if continuity == Continuity::Undefined {
            self.result.undefined = true;
            self.break_path();
            return;
        }
        // A conservative interval enclosure can certify that the complete
        // segment is outside the viewport, not just its sampled probes.
        if continuity == Continuity::Continuous
            && enclosure.is_some_and(|[lo, hi]| hi < self.range[0] || lo > self.range[1])
        {
            self.break_path();
            return;
        }
        let q1 = self.probe(a.x.midpoint(m.x));
        let q3 = self.probe(m.x.midpoint(b.x));
        if self.result.exhausted {
            self.break_path();
            return;
        }
        let probes = [a, q1, m, q3, b];
        if continuity == Continuity::Continuous && probes.iter().all(|p| p.y.is_none()) {
            // Undefined domain, e.g. sqrt(x) for negative x. Base cells and
            // adjacent mixed cells locate the visible boundary without bridges.
            self.break_path();
            return;
        }
        if let [Some(y0), Some(y1), Some(y2), Some(y3), Some(y4)] = probes.map(|p| p.y) {
            let values = [y0, y1, y2, y3, y4];
            let minimum = values.into_iter().fold(f64::INFINITY, f64::min);
            let maximum = values.into_iter().fold(f64::NEG_INFINITY, f64::max);
            // Probe values alone can alias a high-frequency oscillation. The
            // interval enclosure must also bound unsampled extrema near the
            // observed extrema before this cell can become a joined segment.
            let enclosed = enclosure.is_some_and(|[lo, hi]| {
                let span = self.range[1] - self.range[0];
                let missed_low = ((minimum - lo).max(0.) / span) * self.height;
                let missed_high = ((hi - maximum).max(0.) / span) * self.height;
                missed_low <= DEVIATION && missed_high <= DEVIATION
            });
            let deviation = [y1, y2, y3]
                .into_iter()
                .enumerate()
                .map(|(i, y)| self.deviation(y0, y4, y, (i + 1) as f64 / 4.))
                .fold(0., f64::max);
            if continuity == Continuity::Continuous
                && enclosed
                && deviation.is_finite()
                && deviation <= DEVIATION
            {
                self.accept((a.x, y0), (b.x, y4));
                return;
            }
        }
        if depth >= MAX_DEPTH || a.x == q1.x || m.x == q1.x || m.x == q3.x || b.x == q3.x {
            // Do not join any unresolved steep/singular/piecewise interval.
            // A fully undefined or offscreen cell was handled above.
            // Ordinary clipped poles and mixed finite/undefined domain
            // boundaries can leave a tiny gap without an unresolved visible
            // connection. Other uncertified cells are explicitly diagnosed.
            let projected_span = (b.x - a.x).abs() / self.x_span * self.width;
            let tiny = projected_span < 0.1;
            let all_outside = probes
                .iter()
                .all(|p| p.y.is_none_or(|y| y < self.range[0] || y > self.range[1]));
            let domain_edge = probes.iter().any(|p| p.y.is_none());
            if tiny && (all_outside || domain_edge) && continuity == Continuity::Uncertain {
                self.result.undefined = true;
            } else {
                self.result.uncertain = true;
                self.result.uncertain_width += projected_span;
            }
            self.break_path();
            return;
        }
        self.visit(a, q1, m, depth + 1);
        self.visit(m, q3, b, depth + 1);
    }
}

/// Sample in the mathematical coordinate system, intersecting the declared
/// function domain with x_range. Output paths remain in mathematical units.
pub(crate) fn sample(
    coordinates: CoordinateSystem,
    domain: [f64; 2],
    projected_size: Point,
    budget: &mut SampleBudget,
    expression_nodes: usize,
    eval: impl Fn(f64) -> Option<f64>,
    continuity: impl Fn([f64; 2]) -> (Continuity, Option<[f64; 2]>),
) -> PlotSamples {
    let (projected_width, projected_height) = projected_size;
    let lo = domain[0].max(coordinates.x_range[0]);
    let hi = domain[1].min(coordinates.x_range[1]);
    if !lo.is_finite()
        || !hi.is_finite()
        || lo >= hi
        || !projected_width.is_finite()
        || projected_width <= 0.
        || !projected_height.is_finite()
        || projected_height <= 0.
    {
        return PlotSamples::default();
    }
    let mut sampler = Sampler {
        eval,
        continuity,
        budget,
        result: PlotSamples::default(),
        range: coordinates.y_range,
        height: projected_height,
        width: projected_width,
        x_span: coordinates.x_range[1] - coordinates.x_range[0],
        cost: expression_nodes.max(1),
        join: false,
    };
    // Always use enough base cells to detect modest oscillation; cap dense
    // zoomed-out scenes and let the adaptive pass refine observed variation.
    let cells = (projected_width / 4.).ceil().clamp(32., 512.) as usize;
    let mut a = sampler.probe(lo);
    for i in 1..=cells {
        let x = if i == cells {
            hi
        } else {
            interpolate(lo, hi, i as f64 / cells as f64)
        };
        if x <= a.x {
            continue;
        }
        let b = sampler.probe(x);
        let mid = sampler.probe(a.x.midpoint(x));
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
    fn coordinates() -> CoordinateSystem {
        CoordinateSystem::new((0., 0.), [-6., 6.], [-4., 4.], [1., 1.]).unwrap()
    }
    #[test]
    fn mapping_validates_positive_ranges_and_independent_scales() {
        let c = CoordinateSystem::new((10., 20.), [-2., 4.], [-3., 1.], [2., 4.]).unwrap();
        assert_eq!(c.corners(), [(6., 8.), (18., 24.)]);
        assert!(CoordinateSystem::new((0., 0.), [-1., 1.], [-1., 1.], [0., 1.]).is_none());
        assert!(CoordinateSystem::new((1e300, 0.), [-1., 1.], [-1., 1.], [1., 1.]).is_none());
    }
    #[test]
    fn continuous_curve_and_domain_clip() {
        let mut budget = SampleBudget::new();
        let p = sample(
            coordinates(),
            [-2., 2.],
            (600., 400.),
            &mut budget,
            1,
            |x| Some(x * x),
            |[a, b]| {
                (
                    Continuity::Continuous,
                    Some([
                        if a <= 0. && b >= 0. {
                            0.
                        } else {
                            (a * a).min(b * b)
                        },
                        (a * a).max(b * b),
                    ]),
                )
            },
        );
        assert_eq!(p.strokes.len(), 1);
        assert!(!p.uncertain && !p.undefined && !p.exhausted);
        assert_eq!(p.strokes[0].first(), Some(&(-2., 4.)));
        assert_eq!(p.strokes[0].last(), Some(&(2., 4.)));
        assert!(p.strokes[0].len() > 32 && p.evaluations <= CURVE_EVALUATIONS);
    }
    #[test]
    fn pole_and_piecewise_jump_never_join_across_boundary() {
        let mut budget = SampleBudget::new();
        let pole = 0.123456789;
        let sample_pole = sample(
            coordinates(),
            [-6., 6.],
            (600., 400.),
            &mut budget,
            1,
            |x| Some(1. / (x - pole)),
            |[a, b]| {
                if a <= pole && pole <= b {
                    (Continuity::Uncertain, None)
                } else {
                    (
                        Continuity::Continuous,
                        Some([
                            (1. / (a - pole)).min(1. / (b - pole)),
                            (1. / (a - pole)).max(1. / (b - pole)),
                        ]),
                    )
                }
            },
        );
        assert!(sample_pole.strokes.len() >= 2);
        for path in sample_pole.strokes {
            assert!(path.iter().all(|p| p.0 < pole) || path.iter().all(|p| p.0 > pole));
            assert!(path.iter().all(|p| (-4.0..=4.0).contains(&p.1)));
        }
        let jump = sample(
            coordinates(),
            [-6., 6.],
            (600., 400.),
            &mut budget,
            1,
            |x| Some(if x < pole { -1. } else { 1. }),
            |[a, b]| {
                if a <= pole && pole <= b {
                    (Continuity::Uncertain, None)
                } else {
                    (
                        Continuity::Continuous,
                        Some(if b < pole { [-1., -1.] } else { [1., 1.] }),
                    )
                }
            },
        );
        assert!(jump.uncertain && jump.strokes.len() >= 2);
        assert!(jump
            .strokes
            .iter()
            .all(|p| p.windows(2).all(|w| w[0].1 == w[1].1)));
    }
    #[test]
    fn undefined_domain_and_budget_are_bounded() {
        let mut budget = SampleBudget::new();
        let sqrt = sample(
            coordinates(),
            [-6., 6.],
            (600., 400.),
            &mut budget,
            1,
            |x| Some(x.sqrt()),
            |[a, b]| {
                if b < 0. {
                    (Continuity::Undefined, None)
                } else if a >= 0. {
                    (Continuity::Continuous, Some([a.sqrt(), b.sqrt()]))
                } else {
                    (Continuity::Uncertain, None)
                }
            },
        );
        assert!(sqrt.undefined && !sqrt.strokes.is_empty());
        assert!(sqrt.strokes.iter().flatten().all(|p| p.0 >= 0.));
        let mut budget = SampleBudget {
            remaining: 100,
            work_remaining: FRAME_WORK,
        };
        let hard = sample(
            coordinates(),
            [-6., 6.],
            (600., 400.),
            &mut budget,
            1,
            |x| Some((100000. * x).sin()),
            |_| (Continuity::Continuous, Some([-1., 1.])),
        );
        assert!(hard.exhausted);
        assert_eq!(hard.evaluations, 100);
        assert_eq!(budget.remaining, 0);
    }
    #[test]
    fn aliased_probes_do_not_pass_the_interval_enclosure_and_work_is_bounded() {
        // 150 base cells, each with quarter probes: this oscillation makes
        // every initial probe nearly zero. The conservative enclosure
        // reveals missing extrema and forces refinement rather than a flat line.
        let mut budget = SampleBudget::new();
        let result = sample(
            coordinates(),
            [-6., 6.],
            (600., 400.),
            &mut budget,
            1,
            |x| Some((2. * std::f64::consts::PI * 50. * (x + 6.)).sin()),
            |_| (Continuity::Continuous, Some([-1., 1.])),
        );
        assert!(result.exhausted || result.strokes.iter().flatten().any(|p| p.1.abs() > 0.5));
        let mut budget = SampleBudget::new();
        let expensive = sample(
            coordinates(),
            [-6., 6.],
            (600., 400.),
            &mut budget,
            1024,
            |x| Some((1e9 * x).sin()),
            |_| (Continuity::Continuous, Some([-1., 1.])),
        );
        assert!(expensive.exhausted);
        assert!(expensive.work <= CURVE_WORK && expensive.evaluations <= CURVE_WORK / 1024);
    }
}
