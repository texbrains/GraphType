//! Adaptive explicit-function sampling; uncertainty never joins separate paths.
use super::{
    budget::{CURVE_EVALUATIONS, CURVE_WORK},
    clip::{clip, interpolate},
    CoordinateSystem, SampleBudget,
};
use crate::{numeric::Continuity, Point};

pub(super) const MAX_DEPTH: u8 = 18;
// Error is measured in canonical page units; viewport zoom is independent.
pub(super) const DEVIATION: f64 = 0.22;

#[derive(Default, Debug)]
pub(crate) struct PlotSamples {
    pub strokes: Vec<Vec<Point>>,
    pub point: Option<Point>,
    pub unresolved_cells: usize,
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
