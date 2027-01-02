//! Bounded two-variable inequality shading. Interval classification prunes
//! whole boxes; only continuous mixed leaves are triangulated. Undefined
//! domain cells and unresolved same-sign cells are never filled by guessing.
use super::region::{normalize, RegionError, RegionGeometry, Relation, MAX_CELL_EDGES};
use crate::{numeric::Continuity, plot::CoordinateSystem, Point};
use std::collections::HashMap;

const N: f64 = 512.;
const DEPTH: u8 = 9;
const MAX_WORK: usize = 2_000_000;
const MAX_PROBES: usize = 100_000;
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
    fn center(self) -> Point {
        (self.x[0].midpoint(self.x[1]), self.y[0].midpoint(self.y[1]))
    }
    fn children(self) -> [Self; 4] {
        let (x, y) = self.center();
        [
            Self {
                x: [self.x[0], x],
                y: [self.y[0], y],
            },
            Self {
                x: [x, self.x[1]],
                y: [self.y[0], y],
            },
            Self {
                x: [x, self.x[1]],
                y: [y, self.y[1]],
            },
            Self {
                x: [self.x[0], x],
                y: [y, self.y[1]],
            },
        ]
    }
}
struct Sampler<F, G> {
    eval: F,
    enclose: G,
    cs: CoordinateSystem,
    relation: Relation,
    cost: usize,
    work: usize,
    values: HashMap<(u64, u64), Option<f64>>,
    contours: Vec<Vec<Point>>,
    edges: usize,
    unresolved: usize,
    uncertain_area: f64,
    defined: bool,
}
impl<F: Fn(Point) -> Option<f64>, G: Fn([f64; 2], [f64; 2]) -> (Continuity, Option<[f64; 2]>)>
    Sampler<F, G>
{
    fn charge(&mut self) -> Result<(), RegionError> {
        self.work = self.work.saturating_add(self.cost.max(1));
        if self.work > MAX_WORK {
            Err(RegionError::Budget)
        } else {
            Ok(())
        }
    }
    fn math(&self, (u, v): Point) -> Point {
        let interp = |r: [f64; 2], t: f64| {
            if t == 0. {
                r[0]
            } else if t == N {
                r[1]
            } else {
                (r[1] - r[0]).mul_add(t / N, r[0])
            }
        };
        (interp(self.cs.x_range, u), interp(self.cs.y_range, v))
    }
    fn probe(&mut self, p: Point) -> Result<Option<f64>, RegionError> {
        let key = (p.0.to_bits(), p.1.to_bits());
        if let Some(v) = self.values.get(&key) {
            return Ok(*v);
        }
        if self.values.len() >= MAX_PROBES {
            return Err(RegionError::Budget);
        }
        self.charge()?;
        let value = (self.eval)(self.math(p))
            .filter(|x| x.is_finite())
            .map(|x| if self.relation.reverse() { -x } else { x });
        self.defined |= value.is_some();
        self.values.insert(key, value);
        Ok(value)
    }
    fn add(&mut self, ring: Vec<Point>) -> Result<(), RegionError> {
        if ring.len() < 3 {
            return Ok(());
        }
        self.edges = self.edges.saturating_add(ring.len());
        if self.edges > MAX_CELL_EDGES {
            return Err(RegionError::Budget);
        }
        self.contours.push(
            ring.into_iter()
                .map(|p| self.cs.map(self.math(p)))
                .collect(),
        );
        Ok(())
    }
    fn unresolved(&mut self, c: Cell) {
        self.unresolved += 1;
        self.uncertain_area += (c.x[1] - c.x[0]) * (c.y[1] - c.y[0]) / (N * N);
    }
    fn crossing(
        &mut self,
        mut a: Point,
        mut b: Point,
        mut fa: f64,
        mut fb: f64,
    ) -> Result<Option<Point>, RegionError> {
        // Canonical orientation of shared edges makes bisection reproducible.
        if (a.0, a.1) > (b.0, b.1) {
            std::mem::swap(&mut a, &mut b);
            std::mem::swap(&mut fa, &mut fb)
        }
        if fa == 0. {
            return Ok(Some(a));
        }
        if fb == 0. {
            return Ok(Some(b));
        }
        for _ in 0..6 {
            let p = (a.0.midpoint(b.0), a.1.midpoint(b.1));
            let Some(v) = self.probe(p)? else {
                return Ok(None);
            };
            if v == 0. {
                return Ok(Some(p));
            }
            if self.relation.inside(v) == self.relation.inside(fa) {
                a = p;
                fa = v
            } else {
                b = p;
                fb = v
            }
        }
        // Avoid fa-fb overflow by normalizing the magnitudes.
        let m = fa.abs().max(fb.abs());
        let t = (fa.abs() / m) / (fa.abs() / m + fb.abs() / m);
        Ok(Some((
            (b.0 - a.0).mul_add(t, a.0),
            (b.1 - a.1).mul_add(t, a.1),
        )))
    }
    fn triangle(&mut self, p: [Point; 3], v: [f64; 3]) -> Result<Option<Vec<Point>>, RegionError> {
        let mut ring = Vec::new();
        for i in 0..3 {
            let j = (i + 1) % 3;
            let a = self.relation.inside(v[i]);
            let b = self.relation.inside(v[j]);
            if a {
                ring.push(p[i])
            }
            if a != b {
                let Some(q) = self.crossing(p[i], p[j], v[i], v[j])? else {
                    return Ok(None);
                };
                ring.push(q);
            }
        }
        Ok(Some(ring))
    }
    fn uniform(&mut self, c: Cell, inside: bool, depth: u8) -> Result<bool, RegionError> {
        self.charge()?;
        let a = self.math((c.x[0], c.y[0]));
        let b = self.math((c.x[1], c.y[1]));
        let (status, range) = (self.enclose)([a.0, b.0], [a.1, b.1]);
        if status == Continuity::Continuous {
            if let Some([lo, hi]) = range {
                let (lo, hi) = if self.relation.reverse() {
                    (-hi, -lo)
                } else {
                    (lo, hi)
                };
                if (inside && self.relation.inside(hi)) || (!inside && !self.relation.inside(lo)) {
                    return Ok(true);
                }
                if (inside && !self.relation.inside(lo)) || (!inside && self.relation.inside(hi)) {
                    return Ok(false);
                }
            }
        }
        if depth == 0 {
            return Ok(false);
        }
        for child in c.children() {
            if !self.uniform(child, inside, depth - 1)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn visit(&mut self, c: Cell, depth: u8) -> Result<(), RegionError> {
        self.charge()?;
        let a = self.math((c.x[0], c.y[0]));
        let b = self.math((c.x[1], c.y[1]));
        let (continuity, range) = (self.enclose)([a.0, b.0], [a.1, b.1]);
        if continuity == Continuity::Undefined {
            return Ok(());
        }
        if continuity == Continuity::Continuous {
            self.defined = true;
            if let Some([lo, hi]) = range {
                let (lo, hi) = if self.relation.reverse() {
                    (-hi, -lo)
                } else {
                    (lo, hi)
                };
                if self.relation.inside(hi) {
                    return self.add(c.corners().to_vec());
                }
                if !self.relation.inside(lo) {
                    return Ok(());
                }
            }
        }
        if depth < DEPTH {
            for child in c.children() {
                self.visit(child, depth + 1)?
            }
            return Ok(());
        }
        if continuity != Continuity::Continuous {
            self.unresolved(c);
            return Ok(());
        }
        let corners = c.corners();
        let center = c.center();
        let mut values = [0.; 4];
        for i in 0..4 {
            let Some(v) = self.probe(corners[i])? else {
                self.unresolved(c);
                return Ok(());
            };
            values[i] = v;
        }
        let Some(mid) = self.probe(center)? else {
            self.unresolved(c);
            return Ok(());
        };
        let same_corners = values
            .iter()
            .all(|v| self.relation.inside(*v) == self.relation.inside(values[0]));
        if same_corners && self.relation.inside(values[0]) != self.relation.inside(mid) {
            // A feature invisible on all four edges can be an island, a
            // hole, or a thin strip connecting neighboring cells. A fan of
            // triangles would invent disconnected diamonds. Refine within
            // the existing work/edge limits, then explicitly omit uncertainty.
            if depth < DEPTH + 2 {
                for child in c.children() {
                    self.visit(child, depth + 1)?;
                }
            } else {
                self.unresolved(c);
            }
            return Ok(());
        }
        if same_corners {
            // Interval still crosses zero: could hide a tiny island/hole or
            // even root. Do not invent full coverage from identical signs.
            let inside = self.relation.inside(mid);
            if self.uniform(c, inside, 2)? {
                if inside {
                    return self.add(c.corners().to_vec());
                }
            } else {
                self.unresolved(c)
            }
            return Ok(());
        }
        let mut rings = Vec::new();
        for i in 0..4 {
            let j = (i + 1) % 4;
            let Some(r) = self.triangle(
                [corners[i], corners[j], center],
                [values[i], values[j], mid],
            )?
            else {
                self.unresolved(c);
                return Ok(());
            };
            rings.push(r);
        }
        for r in rings {
            self.add(r)?
        }
        Ok(())
    }
}
pub(crate) fn inequality(
    cs: CoordinateSystem,
    relation: Relation,
    cost: usize,
    eval: impl Fn(Point) -> Option<f64>,
    enclose: impl Fn([f64; 2], [f64; 2]) -> (Continuity, Option<[f64; 2]>),
) -> Result<RegionGeometry, RegionError> {
    let mut s = Sampler {
        cs,
        relation,
        cost,
        eval,
        enclose,
        work: 0,
        values: HashMap::new(),
        contours: vec![],
        edges: 0,
        unresolved: 0,
        uncertain_area: 0.,
        defined: false,
    };
    s.visit(
        Cell {
            x: [0., N],
            y: [0., N],
        },
        0,
    )?;
    if !s.defined {
        return Err(RegionError::Undefined);
    }
    let [a, b] = cs.corners();
    let step = ((b.0 - a.0) / N).hypot((b.1 - a.1) / N);
    if !step.is_finite() {
        return Err(RegionError::Precision);
    }
    let mut region = normalize(s.contours, step, true)?;
    region.unresolved_cells = s.unresolved;
    region.unresolved_fraction = s.uncertain_area.min(1.);
    region.unresolved_area = region.unresolved_fraction * (b.0 - a.0) * (b.1 - a.1);
    // Screen very narrow or fragmented polygons, including those created
    // by mixed leaves containing a hidden feature. Work in cell units so
    // swapping/scaling coordinates cannot change the quality classification.
    let dx = (b.0 - a.0) / N;
    let dy = (b.1 - a.1) / N;
    region.underresolved_components = region
        .components
        .iter()
        .filter(|component| {
            let Some(ring) = component.first() else {
                return true;
            };
            let Some(&origin) = ring.first() else {
                return true;
            };
            let p = |v: Point| ((v.0 - origin.0) / dx, (v.1 - origin.1) / dy);
            let mut area = 0.;
            let mut perimeter = 0.;
            for i in 0..ring.len() {
                let a = p(ring[i]);
                let b = p(ring[(i + 1) % ring.len()]);
                area += a.0 * b.1 - a.1 * b.0;
                perimeter += (a.0 - b.0).hypot(a.1 - b.1);
            }
            !area.is_finite()
                || !perimeter.is_finite()
                || perimeter == 0.
                || area.abs() / perimeter < 0.25
        })
        .count();
    if !region.unresolved_area.is_finite() {
        return Err(RegionError::Precision);
    }
    Ok(region)
}
