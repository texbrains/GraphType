//! World-space filled regions and bounded polygon overlay. Editable inputs
//! and source curves remain analytic; polygonization is explicitly approximate.
use crate::{numeric::Expr, Point};
use i_overlay::core::{fill_rule::FillRule, overlay_rule::OverlayRule, single::SingleIntOverlay};
use i_overlay::i_float::int::point::IntPoint;
use kurbo::{BezPath, PathEl};

pub const MAX_REGIONS: usize = 48;
pub const MAX_REGION_INPUTS: usize = 8;
pub const MAX_REGION_EDGES: usize = 8192;
pub(super) const MAX_CELL_EDGES: usize = 65_536;
const GRID: f64 = 1_099_511_627_776.; // 2^40, deliberately below i64 overlay range
const MAX_CANDIDATES: usize = 2_000_000;
type Contour = Vec<Point>;
type IntContour = Vec<IntPoint<i64>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionOp {
    Region,
    Union,
    Intersection,
    Difference,
    Xor,
    Clip,
}
impl RegionOp {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "region" => Self::Region,
            "union" => Self::Union,
            "intersection" => Self::Intersection,
            "difference" => Self::Difference,
            "xor" => Self::Xor,
            "clip" => Self::Clip,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Union => "union",
            Self::Intersection => "intersection",
            Self::Difference => "difference",
            Self::Xor => "xor",
            Self::Clip => "clip",
        }
    }
    pub fn accepts(self, n: usize) -> bool {
        n <= MAX_REGION_INPUTS
            && match self {
                Self::Region => n >= 1,
                Self::Clip => n == 2,
                _ => n >= 2,
            }
    }
    fn rule(self) -> OverlayRule {
        match self {
            Self::Region | Self::Difference => OverlayRule::Difference,
            Self::Union => OverlayRule::Union,
            Self::Intersection | Self::Clip => OverlayRule::Intersect,
            Self::Xor => OverlayRule::Xor,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Lt,
    Le,
    Gt,
    Ge,
}
impl Relation {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "lt" => Self::Lt,
            "le" => Self::Le,
            "gt" => Self::Gt,
            "ge" => Self::Ge,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Lt => "lt",
            Self::Le => "le",
            Self::Gt => "gt",
            Self::Ge => "ge",
        }
    }
    pub fn strict(self) -> bool {
        matches!(self, Self::Lt | Self::Gt)
    }
    pub(super) fn reverse(self) -> bool {
        matches!(self, Self::Gt | Self::Ge)
    }
    pub(super) fn inside(self, v: f64) -> bool {
        if self.strict() {
            v < 0.
        } else {
            v <= 0.
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum RegionSpec {
    Boolean(RegionOp),
    Inequality {
        expression: Expr,
        relation: Relation,
    },
}
impl RegionSpec {
    pub fn source(&self, inputs: &[String]) -> String {
        match self {
            Self::Boolean(op) => format!("{}({})", op.name(), inputs.join(", ")),
            Self::Inequality {
                expression,
                relation,
            } => format!(
                "inequality({}, {}, {})",
                inputs[0],
                expression.source(),
                relation.name()
            ),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionError {
    Budget,
    Precision,
    Undefined,
}
/// Each component's first ring is exterior; following rings are holes.
/// Winding is normalized by the integer overlay engine. A resolution is
/// geometric approximation scale, NOT a certification of arbitrary topology.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionGeometry {
    pub components: Vec<Vec<Contour>>,
    pub resolution: f64,
    pub unresolved_cells: usize,
    pub unresolved_fraction: f64,
    /// World area of omitted cells, not a bound on polygonization error.
    pub unresolved_area: f64,
    /// Components with an effective width below a quarter sampling cell.
    pub underresolved_components: usize,
    /// Omitted input cells may change the topology of the entire Boolean result.
    pub incomplete_operands: bool,
}
impl RegionGeometry {
    pub fn empty(&self) -> bool {
        self.components.is_empty()
    }
    pub fn holes(&self) -> usize {
        self.components
            .iter()
            .map(|c| c.len().saturating_sub(1))
            .sum()
    }
    pub fn edge_count(&self) -> usize {
        self.components.iter().flatten().map(Vec::len).sum()
    }
    pub fn publishable(&self) -> bool {
        !self.incomplete_operands
            && self.underresolved_components == 0
            && (self.unresolved_cells == 0
                || (self.components.len() == 1
                    && self.unresolved_fraction <= 0.005
                    && self
                        .area_estimate()
                        .is_some_and(|area| area > 0. && self.unresolved_area <= 0.01 * area)))
    }
    pub fn boundary(&self) -> BezPath {
        let mut path = BezPath::new();
        for ring in self.components.iter().flatten() {
            if let Some(p) = ring.first() {
                path.move_to(*p);
                for &p in &ring[1..] {
                    path.line_to(p);
                }
                path.close_path();
            }
        }
        path
    }
    pub fn area_estimate(&self) -> Option<f64> {
        let mut area = 0.;
        for ring in self.components.iter().flatten() {
            let a = *ring.first()?;
            let cross = |p: Point, q: Point| (p.0 - a.0) * (q.1 - a.1) - (p.1 - a.1) * (q.0 - a.0);
            area += ring.windows(2).map(|w| cross(w[0], w[1])).sum::<f64>() / 2.;
        }
        area.is_finite().then_some(area.abs())
    }
    pub fn from_triangle(points: [Point; 3]) -> Result<Self, RegionError> {
        normalize(vec![points.to_vec()], 0., false)
    }
    pub fn from_circle(center: Point, r: f64) -> Result<Self, RegionError> {
        if !r.is_finite() || r <= 0. {
            return Err(RegionError::Precision);
        }
        // 512 chords: sagitta < 1.9e-5*r.
        let ring = (0..512)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / 512.;
                (r.mul_add(a.cos(), center.0), r.mul_add(a.sin(), center.1))
            })
            .collect();
        normalize(
            vec![ring],
            r * (1. - (std::f64::consts::PI / 512.).cos()),
            false,
        )
    }
    pub fn from_path(path: &BezPath) -> Result<Self, RegionError> {
        let mut points = Vec::new();
        // Use the control hull extent, rather than page pixels or the camera.
        let mut lo = (f64::INFINITY, f64::INFINITY);
        let mut hi = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for e in path.elements() {
            let mut include = |p: kurbo::Point| {
                lo.0 = lo.0.min(p.x);
                lo.1 = lo.1.min(p.y);
                hi.0 = hi.0.max(p.x);
                hi.1 = hi.1.max(p.y);
            };
            match *e {
                PathEl::MoveTo(p) | PathEl::LineTo(p) => include(p),
                PathEl::QuadTo(a, b) => {
                    include(a);
                    include(b)
                }
                PathEl::CurveTo(a, b, c) => {
                    include(a);
                    include(b);
                    include(c)
                }
                PathEl::ClosePath => {}
            }
        }
        let span = (hi.0 - lo.0).max(hi.1 - lo.1);
        if !span.is_finite() || span <= 0. {
            return Err(RegionError::Precision);
        }
        let tolerance = span * 1e-5;
        let mut last = (0., 0.);
        let mut closed = false;
        let mut curved = false;
        for e in path.elements() {
            let xy = |p: kurbo::Point| (p.x, p.y);
            match *e {
                PathEl::MoveTo(p) if points.is_empty() => {
                    last = xy(p);
                    points.push(last);
                }
                PathEl::LineTo(p) => {
                    last = xy(p);
                    points.push(last);
                }
                PathEl::QuadTo(a, b) => {
                    curved = true;
                    flatten(&[last, xy(a), xy(b)], tolerance, 0, &mut points)?;
                    last = xy(b);
                }
                PathEl::CurveTo(a, b, c) => {
                    curved = true;
                    flatten(&[last, xy(a), xy(b), xy(c)], tolerance, 0, &mut points)?;
                    last = xy(c);
                }
                PathEl::ClosePath => closed = true,
                _ => return Err(RegionError::Undefined),
            }
            if points.len() > MAX_REGION_EDGES {
                return Err(RegionError::Budget);
            }
        }
        if !closed {
            return Err(RegionError::Undefined);
        }
        normalize(vec![points], if curved { tolerance } else { 0. }, false)
    }
    pub fn combine(&self, other: &Self, op: RegionOp) -> Result<Self, RegionError> {
        // When operands differ greatly in scale, a coarse approximation
        // of one boundary can completely swallow the other's detail.
        // Reject rather than imply a reliable small-scale topology.
        let extent = |r: &Self| {
            let mut min = (f64::INFINITY, f64::INFINITY);
            let mut max = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            for &(x, y) in r.components.iter().flatten().flatten() {
                min.0 = min.0.min(x);
                min.1 = min.1.min(y);
                max.0 = max.0.max(x);
                max.1 = max.1.max(y);
            }
            (max.0 - min.0).max(max.1 - min.1)
        };
        if !self.empty()
            && !other.empty()
            && self.resolution.max(other.resolution) > 0.05 * extent(self).min(extent(other))
        {
            return Err(RegionError::Precision);
        }
        let a: Vec<_> = self.components.iter().flatten().cloned().collect();
        let b: Vec<_> = other.components.iter().flatten().cloned().collect();
        let (components, quantization) = overlay(&a, &b, op.rule(), false)?;
        Ok(Self {
            components,
            resolution: self.resolution.max(other.resolution) + quantization,
            unresolved_cells: self.unresolved_cells.saturating_add(other.unresolved_cells),
            unresolved_fraction: (self.unresolved_fraction + other.unresolved_fraction).min(1.),
            unresolved_area: self.unresolved_area + other.unresolved_area,
            underresolved_components: self
                .underresolved_components
                .saturating_add(other.underresolved_components),
            incomplete_operands: self.incomplete_operands
                || other.incomplete_operands
                || self.unresolved_cells != 0
                || other.unresolved_cells != 0
                || self.underresolved_components != 0
                || other.underresolved_components != 0,
        })
    }
}
fn flatten(
    control: &[Point],
    tolerance: f64,
    depth: u8,
    out: &mut Contour,
) -> Result<(), RegionError> {
    let a = control[0];
    let b = *control.last().unwrap();
    let n = (control.len() - 1) as f64;
    let sufficient = control.iter().enumerate().all(|(i, p)| {
        let t = i as f64 / n;
        let q = ((b.0 - a.0).mul_add(t, a.0), (b.1 - a.1).mul_add(t, a.1));
        (p.0 - q.0).hypot(p.1 - q.1) <= tolerance
    });
    if sufficient {
        if out.len() >= MAX_REGION_EDGES {
            return Err(RegionError::Budget);
        }
        out.push(b);
        return Ok(());
    }
    if depth >= 18 {
        return Err(RegionError::Precision);
    }
    let mut current = control.to_vec();
    let mut left = vec![a];
    let mut right = vec![b];
    while current.len() > 1 {
        current = current
            .windows(2)
            .map(|w| (w[0].0.midpoint(w[1].0), w[0].1.midpoint(w[1].1)))
            .collect();
        left.push(current[0]);
        right.push(*current.last().unwrap());
    }
    right.reverse();
    flatten(&left, tolerance, depth + 1, out)?;
    flatten(&right, tolerance, depth + 1, out)
}

pub(super) fn normalize(
    contours: Vec<Contour>,
    resolution: f64,
    cells: bool,
) -> Result<RegionGeometry, RegionError> {
    let (components, quantization) = overlay(&contours, &[], OverlayRule::Subject, cells)?;
    Ok(RegionGeometry {
        components,
        resolution: resolution + quantization,
        ..Default::default()
    })
}
/// Explicit quantization instead of implicit floating conversion. Preflight
/// near-coincident feature loss and a deterministic intersection budget.
fn overlay(
    a: &[Contour],
    b: &[Contour],
    rule: OverlayRule,
    cells: bool,
) -> Result<(Vec<Vec<Contour>>, f64), RegionError> {
    let total = a.iter().chain(b).map(Vec::len).sum::<usize>();
    if total
        > if cells {
            MAX_CELL_EDGES
        } else {
            MAX_REGION_EDGES * 2
        }
    {
        return Err(RegionError::Budget);
    }
    if total == 0 {
        return Ok((vec![], 0.));
    }
    let mut lo = (f64::INFINITY, f64::INFINITY);
    let mut hi = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for &(x, y) in a.iter().chain(b).flatten() {
        if !x.is_finite() || !y.is_finite() {
            return Err(RegionError::Precision);
        }
        lo.0 = lo.0.min(x);
        lo.1 = lo.1.min(y);
        hi.0 = hi.0.max(x);
        hi.1 = hi.1.max(y);
    }
    let span = (hi.0 - lo.0).max(hi.1 - lo.1);
    if !span.is_finite() {
        return Err(RegionError::Precision);
    }
    if span == 0. {
        return Ok((vec![], 0.));
    }
    let center = (lo.0.midpoint(hi.0), lo.1.midpoint(hi.1));
    let convert = |rings: &[Contour]| -> Result<Vec<IntContour>, RegionError> {
        let mut out = Vec::new();
        for ring in rings {
            let mut result = Vec::new();
            let mut last = None;
            for &p in ring {
                let q = IntPoint::new(
                    (((p.0 - center.0) / span) * GRID).round() as i64,
                    (((p.1 - center.1) / span) * GRID).round() as i64,
                );
                if result.last() == Some(&q) {
                    if !cells && last.is_some_and(|x| x != p) {
                        return Err(RegionError::Precision);
                    }
                } else {
                    result.push(q)
                }
                last = Some(p);
            }
            if result.len() > 1 && result.first() == result.last() {
                if !cells && ring.first() != ring.last() {
                    return Err(RegionError::Precision);
                }
                result.pop();
            }
            if result.len() >= 3 {
                out.push(result)
            } else if !cells && ring.iter().any(|p| *p != ring[0]) && ring.len() >= 3 {
                // Collinear/repeated input is permitted when represented
                // faithfully; only a quantized-away distinct contour fails.
                let distinct = ring.iter().filter(|p| **p != ring[0]).count();
                if distinct >= 2 && result.len() < 2 {
                    return Err(RegionError::Precision);
                }
            }
        }
        Ok(out)
    };
    let a = convert(a)?;
    let b = convert(b)?;
    let mut boxes = Vec::new();
    for ring in a.iter().chain(&b) {
        for i in 0..ring.len() {
            let p = ring[i];
            let q = ring[(i + 1) % ring.len()];
            boxes.push((p.x.min(q.x), p.x.max(q.x), p.y.min(q.y), p.y.max(q.y)));
        }
    }
    // Pick the cheaper sweep direction by counting projected overlap
    // pairs in O(n log n). Vertical and horizontal constructions must
    // not have different resource limits just because of orientation.
    let projected_pairs = |axis: usize| {
        let mut starts: Vec<_> = boxes
            .iter()
            .map(|b| if axis == 0 { b.0 } else { b.2 })
            .collect();
        let mut ends: Vec<_> = boxes
            .iter()
            .map(|b| if axis == 0 { b.1 } else { b.3 })
            .collect();
        starts.sort_unstable();
        ends.sort_unstable();
        let mut pairs = 0u64;
        let mut active_end = 0usize;
        for (i, start) in starts.into_iter().enumerate() {
            while active_end < ends.len() && ends[active_end] < start {
                active_end += 1;
            }
            pairs += (i - active_end) as u64;
        }
        pairs
    };
    if projected_pairs(1) < projected_pairs(0) {
        for b in &mut boxes {
            *b = (b.2, b.3, b.0, b.1);
        }
    }
    boxes.sort_unstable_by_key(|b| b.0);
    let mut candidates = 0usize;
    // Orthogonal cell unions have regular shared boundaries; cap even those.
    let mut scans = 0usize;
    for (i, &(_, right, bottom, top)) in boxes.iter().enumerate() {
        for &(left, _, lo, hi) in &boxes[i + 1..] {
            if left > right {
                break;
            }
            scans += 1;
            if scans > 20_000_000 {
                return Err(RegionError::Budget);
            }
            if lo <= top && hi >= bottom {
                candidates += 1;
                if candidates > MAX_CANDIDATES {
                    return Err(RegionError::Budget);
                }
            }
        }
    }
    let int = a.overlay(&b, rule, FillRule::NonZero);
    let count = int.iter().flatten().map(Vec::len).sum::<usize>();
    if count > MAX_REGION_EDGES {
        return Err(RegionError::Budget);
    }
    let mut components = Vec::new();
    for shape in int {
        let mut rings = Vec::new();
        for ring in shape {
            let ring: Contour = ring
                .into_iter()
                .map(|p| {
                    (
                        (p.x as f64 / GRID).mul_add(span, center.0),
                        (p.y as f64 / GRID).mul_add(span, center.1),
                    )
                })
                .collect();
            if ring.iter().any(|p| !p.0.is_finite() || !p.1.is_finite())
                || ring.windows(2).any(|w| w[0] == w[1])
                || (ring.len() > 1 && ring.first() == ring.last())
            {
                return Err(RegionError::Precision);
            }
            rings.push(ring);
        }
        components.push(rings);
    }
    Ok((
        components,
        span / GRID + 4. * f64::EPSILON * center.0.abs().max(center.1.abs()),
    ))
}
