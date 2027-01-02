//! Conservative interval-pruned adaptive contouring in the declared finite
//! mathematical box. The polylines are an approximation, not a topology proof.
use super::{
    budget::{CURVE_EVALUATIONS, CURVE_WORK},
    CoordinateSystem, PlotSamples, SampleBudget,
};
use crate::{numeric::Continuity, Point};
use std::collections::{BTreeMap, HashMap, HashSet};

type Key = (u64, u64);
fn key((x, y): Point) -> Key {
    (
        (if x == 0. { 0. } else { x }).to_bits(),
        (if y == 0. { 0. } else { y }).to_bits(),
    )
}
#[derive(Clone, Copy)]
struct Cell {
    x: [f64; 2],
    y: [f64; 2],
}
impl Cell {
    fn corners(self) -> [Point; 4] {
        [
            (self.x[0], self.y[0]),
            (self.x[1], self.y[0]),
            (self.x[1], self.y[1]),
            (self.x[0], self.y[1]),
        ]
    }
    fn middle(self) -> Point {
        (self.x[0].midpoint(self.x[1]), self.y[0].midpoint(self.y[1]))
    }
    fn children(self) -> Option<[Self; 4]> {
        let (mx, my) = self.middle();
        if mx == self.x[0] || mx == self.x[1] || my == self.y[0] || my == self.y[1] {
            return None;
        }
        let [a, b] = self.x;
        let [c, d] = self.y;
        Some([
            Self {
                x: [a, mx],
                y: [c, my],
            },
            Self {
                x: [mx, b],
                y: [c, my],
            },
            Self {
                x: [mx, b],
                y: [my, d],
            },
            Self {
                x: [a, mx],
                y: [my, d],
            },
        ])
    }
}
struct Sampler<'a, F, G> {
    eval: F,
    enclose: G,
    budget: &'a mut SampleBudget,
    result: PlotSamples,
    cost: usize,
    ranges: [[f64; 2]; 2],
    size: Point,
    values: HashMap<Key, Option<f64>>,
    edges: HashMap<(Key, Key), Option<Point>>,
    segments: Vec<[Point; 2]>,
    corner_zeros: Vec<(Point, Cell)>,
}
impl<F: Fn(Point) -> Option<f64>, G: Fn([f64; 2], [f64; 2]) -> (Continuity, Option<[f64; 2]>)>
    Sampler<'_, F, G>
{
    fn charge(&mut self, n: usize) -> bool {
        if self.result.evaluations.saturating_add(n) > CURVE_EVALUATIONS
            || self.result.work.saturating_add(self.cost) > CURVE_WORK
            || !self.budget.reserve(n, self.cost)
        {
            self.result.exhausted = true;
            return false;
        }
        self.result.evaluations += n;
        self.result.work += self.cost;
        true
    }
    fn probe(&mut self, p: Point) -> Option<f64> {
        if let Some(v) = self.values.get(&key(p)) {
            return *v;
        }
        if !self.charge(1) {
            return None;
        }
        let v = (self.eval)(p).filter(|v| v.is_finite());
        self.result.defined |= v.is_some();
        self.result.undefined |= v.is_none();
        self.values.insert(key(p), v);
        v
    }
    fn extent(&self, c: Cell) -> f64 {
        ((c.x[1] - c.x[0]) / (self.ranges[0][1] - self.ranges[0][0]) * self.size.0)
            .max((c.y[1] - c.y[0]) / (self.ranges[1][1] - self.ranges[1][0]) * self.size.1)
    }
    fn unresolved(&mut self, c: Cell) {
        self.result.uncertain = true;
        self.result.unresolved_cells += 1;
        self.result.uncertain_width = self.result.uncertain_width.max(self.extent(c));
    }
    fn push(&mut self, a: Point, b: Point) {
        if a != b {
            self.segments.push([a, b]);
        }
    }
    fn root(&mut self, mut a: Point, mut b: Point, mut fa: f64, mut fb: f64) -> Option<Point> {
        if fa == 0. {
            return Some(a);
        }
        if fb == 0. {
            return Some(b);
        }
        if fa.is_sign_positive() == fb.is_sign_positive() {
            return None;
        }
        if key(a) > key(b) {
            std::mem::swap(&mut a, &mut b);
            std::mem::swap(&mut fa, &mut fb);
        }
        let id = (key(a), key(b));
        if let Some(p) = self.edges.get(&id) {
            return *p;
        }
        // Fixed bounded bisection, then stable secant interpolation within
        // the bracket. Identical edge roots are reused by adjacent cells.
        let mut exact = None;
        for _ in 0..5 {
            let p = (a.0.midpoint(b.0), a.1.midpoint(b.1));
            if p == a || p == b {
                break;
            }
            let f = self.probe(p)?;
            if f == 0. {
                exact = Some(p);
                break;
            }
            if f.is_sign_positive() == fa.is_sign_positive() {
                a = p;
                fa = f;
            } else {
                b = p;
                fb = f;
            }
        }
        let p = exact.unwrap_or_else(|| {
            let m = fa.abs().max(fb.abs());
            let t = (fa.abs() / m) / ((fa.abs() / m) + (fb.abs() / m));
            (
                super::clip::interpolate(a.0, b.0, t),
                super::clip::interpolate(a.1, b.1, t),
            )
        });
        self.edges.insert(id, Some(p));
        Some(p)
    }
    // Further subdivide a same-sign cell only to prove it is empty.
    // Drawing at a different leaf depth would create unmatched edge roots
    // (T-junctions). If proof fails, retain the original unresolved cell.
    fn zero_free(&mut self, c: Cell, depth: u8) -> bool {
        if !self.charge(0) {
            return false;
        }
        let (status, range) = (self.enclose)(c.x, c.y);
        if status == Continuity::Undefined
            || (status == Continuity::Continuous && range.is_some_and(|[a, b]| a > 0. || b < 0.))
        {
            return true;
        }
        depth > 0
            && c.children().is_some_and(|children| {
                children
                    .into_iter()
                    .all(|child| self.zero_free(child, depth - 1))
            })
    }
    fn visit(&mut self, c: Cell, depth: u8) {
        if self.result.exhausted || !self.charge(0) {
            return;
        }
        let (status, range) = (self.enclose)(c.x, c.y);
        if status == Continuity::Undefined {
            self.result.undefined = true;
            return;
        }
        if status == Continuity::Continuous {
            self.result.defined = true;
            if range.is_some_and(|[a, b]| a > 0. || b < 0.) {
                return;
            }
            if range == Some([0., 0.]) {
                self.unresolved(c);
                return;
            } // a zero region, not a curve
        }
        let extent = self.extent(c);
        if depth < 18 && extent > 1.0 {
            if let Some(children) = c.children() {
                for child in children {
                    self.visit(child, depth + 1);
                }
                return;
            }
        }
        if status != Continuity::Continuous {
            self.unresolved(c);
            return;
        }
        let pts = c.corners();
        let [Some(f0), Some(f1), Some(f2), Some(f3)] = pts.map(|p| self.probe(p)) else {
            self.unresolved(c);
            return;
        };
        let values = [f0, f1, f2, f3];
        let Some(mid) = self.probe(c.middle()) else {
            self.unresolved(c);
            return;
        };
        let scale = values.into_iter().map(f64::abs).fold(mid.abs(), f64::max);
        if scale == 0. {
            // A field indistinguishable from zero at the probes is not
            // evidence of a one-dimensional locus.
            self.unresolved(c);
            return;
        }
        if values
            .iter()
            .all(|v| *v != 0. && v.is_sign_positive() == mid.is_sign_positive())
            && mid != 0.
        {
            // An interval can be wide because of repeated variables; a few
            // deeper zero-free checks remove false-positive unresolved cells.
            // A small loop or even-multiplicity zero is never silently dropped.
            if !self.zero_free(c, 3) {
                self.unresolved(c);
            }
            return;
        }
        // Axis-aligned zero edges are common at xy=0 and x=0. Confirm an
        // interval enclosure along the edge and an exact midpoint zero
        // before using it; otherwise treat the cell as unresolved.
        let mut crossings = Vec::new();
        let mut zero_edges = Vec::new();
        let mut ambiguous = false;
        for i in 0..4 {
            let j = (i + 1) % 4;
            let a = pts[i];
            let b = pts[j];
            let fa = values[i];
            let fb = values[j];
            if fa == 0. && fb == 0. {
                let midp = (a.0.midpoint(b.0), a.1.midpoint(b.1));
                if !self.charge(0) {
                    return;
                }
                let (s, enclosure) =
                    (self.enclose)([a.0.min(b.0), a.0.max(b.0)], [a.1.min(b.1), a.1.max(b.1)]);
                if s == Continuity::Continuous
                    && enclosure.is_some_and(|[lo, hi]| {
                        lo.abs().max(hi.abs())
                            <= (64. * f64::EPSILON * scale).max(f64::MIN_POSITIVE)
                    })
                    && self.probe(midp) == Some(0.)
                {
                    zero_edges.push([a, b]);
                } else {
                    ambiguous = true;
                }
            } else if fa == 0. || fb == 0. || fa.is_sign_positive() != fb.is_sign_positive() {
                if let Some(p) = self.root(a, b, fa, fb) {
                    if !crossings.contains(&p) {
                        crossings.push(p);
                    }
                } else {
                    ambiguous = true;
                }
            }
        }
        if self.result.exhausted {
            return;
        }
        if ambiguous {
            self.unresolved(c);
            return;
        }
        if !zero_edges.is_empty() {
            // Remove the shared endpoints of separately verified zero edges.
            crossings.retain(|p| !zero_edges.iter().any(|edge| edge.contains(p)));
            if crossings.is_empty() {
                for [a, b] in zero_edges {
                    self.push(a, b);
                }
                return;
            }
            self.unresolved(c);
            return;
        }
        match crossings.as_slice() {
            [a, b] => self.push(*a, *b),
            [a, b, d, e] => {
                self.unresolved(c);
                // A center sample chooses the local marching-squares pairing,
                // but is not a proof of the topology. Keep ambiguous exact-zero
                // centers unresolved, without inventing junctions.
                if mid == 0. {
                    // Do not invent a connection in this cell.
                } else if mid.is_sign_positive() == values[0].is_sign_positive() {
                    self.push(*a, *b);
                    self.push(*d, *e);
                } else {
                    self.push(*a, *e);
                    self.push(*b, *d);
                }
            }
            [p] if values.contains(&0.)
                && values
                    .iter()
                    .filter(|v| **v != 0.)
                    .all(|v| v.is_sign_positive() == mid.is_sign_positive()) =>
            {
                // Shared zero at a cell corner: neighboring cells may supply
                // actual branches. Record only a possible isolated zero;
                // final classification remains explicitly approximate.
                self.corner_zeros.push((*p, c));
            }
            _ => self.unresolved(c),
        }
    }
}
// Merge only degree-two vertices of actual common edges. Junctions and
// disconnected components remain separate; no nearest-neighbor bridging.
fn stitch(segments: Vec<[Point; 2]>) -> Vec<Vec<Point>> {
    let mut seen = HashSet::new();
    let mut edges = Vec::new();
    let mut adj = BTreeMap::<Key, Vec<usize>>::new();
    for [a, b] in segments {
        let ka = key(a);
        let kb = key(b);
        let k = if ka < kb { (ka, kb) } else { (kb, ka) };
        if ka == kb || !seen.insert(k) {
            continue;
        }
        let i = edges.len();
        edges.push([a, b]);
        adj.entry(ka).or_default().push(i);
        adj.entry(kb).or_default().push(i);
    }
    let mut used = vec![false; edges.len()];
    let mut result = Vec::new();
    fn walk(
        start: Key,
        edge: usize,
        edges: &[[Point; 2]],
        adj: &BTreeMap<Key, Vec<usize>>,
        used: &mut [bool],
    ) -> Vec<Point> {
        let mut next = start;
        let mut i = edge;
        let mut out = Vec::new();
        while !used[i] {
            used[i] = true;
            let [a, b] = edges[i];
            let (from, to) = if key(a) == next { (a, b) } else { (b, a) };
            if out.is_empty() {
                out.push(from);
            }
            out.push(to);
            next = key(to);
            let incident = &adj[&next];
            if incident.len() != 2 {
                break;
            }
            let Some(e) = incident.iter().find(|&&j| !used[j]) else {
                break;
            };
            i = *e;
        }
        out
    }
    for (&node, ids) in &adj {
        if ids.len() != 2 {
            for &i in ids {
                if !used[i] {
                    result.push(walk(node, i, &edges, &adj, &mut used));
                }
            }
        }
    }
    for (i, e) in edges.iter().enumerate() {
        if !used[i] {
            result.push(walk(key(e[0]), i, &edges, &adj, &mut used));
        }
    }
    result
}
pub(crate) fn sample_implicit(
    c: CoordinateSystem,
    size: Point,
    budget: &mut SampleBudget,
    cost: usize,
    eval: impl Fn(Point) -> Option<f64>,
    enclose: impl Fn([f64; 2], [f64; 2]) -> (Continuity, Option<[f64; 2]>),
) -> PlotSamples {
    let mut s = Sampler {
        eval,
        enclose,
        budget,
        result: PlotSamples::default(),
        cost,
        ranges: [c.x_range, c.y_range],
        size,
        values: HashMap::new(),
        edges: HashMap::new(),
        segments: Vec::new(),
        corner_zeros: Vec::new(),
    };
    s.visit(
        Cell {
            x: c.x_range,
            y: c.y_range,
        },
        0,
    );
    let incident: HashSet<_> = s.segments.iter().flatten().copied().map(key).collect();
    for (p, c) in std::mem::take(&mut s.corner_zeros) {
        if !incident.contains(&key(p)) {
            s.unresolved(c);
        }
    }
    s.result.strokes = stitch(s.segments);
    s.result
}
