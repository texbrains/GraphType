//! Mathematical parameterizations for geometry-to-numerical interoperability.
//! Independent of viewport samples; evaluated captures form cache identity.
use crate::{
    numeric::{polar_enclosure, BoundFunction, Continuity, Expr},
    plot::CoordinateSystem,
    Circle, Point,
};
use kurbo::{BezPath, ParamCurve, ParamCurveDeriv, PathSeg, Shape as _};
use std::{collections::BTreeMap, f64::consts::TAU, sync::Arc};

mod validation;

pub const MAX_CURVE_OPERATIONS: usize = 64;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveOp {
    Point,
    Tangent,
    Intersection,
    LevelIntersection,
    LevelTangent,
    Trim,
    Locus,
}
impl CurveOp {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "pointon" => Self::Point,
            "tangentat" => Self::Tangent,
            "curveintersect" => Self::Intersection,
            "levelintersect" => Self::LevelIntersection,
            "leveltangent" => Self::LevelTangent,
            "trim" => Self::Trim,
            "locus" => Self::Locus,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Point => "pointon",
            Self::Tangent => "tangentat",
            Self::Intersection => "curveintersect",
            Self::LevelIntersection => "levelintersect",
            Self::LevelTangent => "leveltangent",
            Self::Trim => "trim",
            Self::Locus => "locus",
        }
    }
    pub fn operands(self) -> usize {
        if matches!(
            self,
            Self::Intersection | Self::LevelIntersection | Self::LevelTangent | Self::Locus
        ) {
            2
        } else {
            1
        }
    }
    pub fn parameters(self) -> usize {
        if self == Self::LevelTangent {
            0
        } else if matches!(self, Self::Point | Self::Tangent) {
            1
        } else {
            2
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum ExpressionCurve {
    Explicit(Expr),
    Parametric(Expr, Expr),
    Polar(Expr),
}
#[derive(Clone, Debug, PartialEq)]
pub enum CurveBody {
    Expressions {
        coordinates: CoordinateSystem,
        expression: ExpressionCurve,
        values: BTreeMap<String, f64>,
        functions: BTreeMap<String, Arc<BoundFunction>>,
    },
    Path(Arc<BezPath>),
    Circle(Circle),
    Line([Point; 2]),
    Ellipse {
        coordinates: CoordinateSystem,
        center: Point,
        u: Point,
        v: Point,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub struct CurveGeometry {
    pub domain: [f64; 2],
    pub body: CurveBody,
}
fn sub(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}
fn add(a: Point, b: Point) -> Point {
    (a.0 + b.0, a.1 + b.1)
}
fn mul(a: Point, s: f64) -> Point {
    (a.0 * s, a.1 * s)
}
fn norm(a: Point) -> f64 {
    a.0.hypot(a.1)
}
fn cross(a: Point, b: Point) -> f64 {
    a.0.mul_add(b.1, -a.1 * b.0)
}
fn finite(a: Point) -> bool {
    a.0.is_finite() && a.1.is_finite()
}
fn xy(p: kurbo::Point) -> Point {
    (p.x, p.y)
}
fn vector(v: kurbo::Vec2) -> Point {
    (v.x, v.y)
}
fn interval(a: f64, b: f64) -> [f64; 2] {
    [a.min(b), a.max(b)]
}
fn scaled_range(range: [f64; 2], scale: f64, origin: f64) -> [f64; 2] {
    [
        range[0].mul_add(scale, origin).next_down(),
        range[1].mul_add(scale, origin).next_up(),
    ]
}
type Range = [f64; 2];
type Velocity = [Range; 2];
fn radd(a: Range, b: Range) -> Range {
    [(a[0] + b[0]).next_down(), (a[1] + b[1]).next_up()]
}
fn rneg(a: Range) -> Range {
    [-a[1], -a[0]]
}
fn rsub(a: Range, b: Range) -> Range {
    radd(a, rneg(b))
}
fn rmul(a: Range, b: Range) -> Range {
    let v = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    if !v.into_iter().all(f64::is_finite) {
        return [f64::NAN; 2];
    }
    [
        v.into_iter().fold(f64::INFINITY, f64::min).next_down(),
        v.into_iter().fold(f64::NEG_INFINITY, f64::max).next_up(),
    ]
}
fn rscale(a: Range, b: f64) -> Range {
    rmul(a, [b, b])
}
fn excludes_zero(r: Range) -> bool {
    r.into_iter().all(f64::is_finite) && (r[0] > 0. || r[1] < 0.)
}
fn nonzero(v: Velocity) -> bool {
    v.into_iter().any(excludes_zero)
}
fn hull<const N: usize>(p: [kurbo::Point; N]) -> Velocity {
    let range = |f: fn(kurbo::Point) -> f64| {
        [
            p.into_iter()
                .map(f)
                .fold(f64::INFINITY, f64::min)
                .next_down(),
            p.into_iter()
                .map(f)
                .fold(f64::NEG_INFINITY, f64::max)
                .next_up(),
        ]
    };
    [range(|p| p.x), range(|p| p.y)]
}
fn local_radius(t: f64) -> f64 {
    1e-5 * (1. + t.abs())
}

impl CurveGeometry {
    pub fn path(path: Arc<BezPath>) -> Option<Self> {
        let n = path.segments().count();
        (n > 0).then_some(Self {
            domain: [0., n as f64],
            body: CurveBody::Path(path),
        })
    }
    pub fn line(points: [Point; 2], finite: bool) -> Self {
        Self {
            domain: if finite { [0., 1.] } else { [-1e6, 1e6] },
            body: CurveBody::Line(points),
        }
    }
    pub fn circle(circle: Circle) -> Self {
        Self {
            domain: [0., TAU],
            body: CurveBody::Circle(circle),
        }
    }
    pub fn restrict(&self, limits: [f64; 2]) -> Option<Self> {
        (limits[0] < limits[1] && limits.into_iter().all(|t| self.contains(t))).then(|| Self {
            domain: limits,
            body: self.body.clone(),
        })
    }
    pub fn contains(&self, t: f64) -> bool {
        t.is_finite() && self.domain[0] <= t && t <= self.domain[1]
    }
    fn segment(path: &BezPath, t: f64) -> Option<(PathSeg, f64, usize)> {
        let n = path.segments().count();
        let i = (t.floor() as usize).min(n.checked_sub(1)?);
        Some((path.segments().nth(i)?, t - i as f64, i))
    }
    pub fn point(&self, t: f64) -> Option<Point> {
        self.evaluate(t, false).map(|v| v.0)
    }
    pub fn jet(&self, t: f64) -> Option<(Point, Point)> {
        self.evaluate(t, true)
    }
    fn evaluate(&self, t: f64, derivative: bool) -> Option<(Point, Point)> {
        if !self.contains(t) {
            return None;
        }
        let (p, d) = match &self.body {
            CurveBody::Expressions {
                coordinates: cs,
                expression,
                values,
                functions,
            } => {
                let calc = |e: &Expr, local: &str| {
                    if derivative {
                        e.derivative(
                            local,
                            t,
                            |s| values.get(s).copied(),
                            |s| functions.get(s).cloned(),
                        )
                    } else {
                        e.eval_local_with_functions(
                            local,
                            t,
                            |s| values.get(s).copied(),
                            |s| functions.get(s).cloned(),
                        )
                        .ok()
                        .map(|v| (v, 0.))
                    }
                };
                let (p, d) = match expression {
                    ExpressionCurve::Explicit(e) => {
                        let (y, dy) = calc(e, "x")?;
                        ((t, y), (1., dy))
                    }
                    ExpressionCurve::Parametric(x, y) => {
                        let (x, dx) = calc(x, "t")?;
                        let (y, dy) = calc(y, "t")?;
                        ((x, y), (dx, dy))
                    }
                    ExpressionCurve::Polar(r) => {
                        let (r, dr) = calc(r, "theta")?;
                        let (s, c) = t.sin_cos();
                        ((r * c, r * s), (dr * c - r * s, dr * s + r * c))
                    }
                };
                (cs.map(p), (d.0 * cs.scale[0], d.1 * cs.scale[1]))
            }
            CurveBody::Path(path) => {
                let (mut seg, mut u, mut i) = Self::segment(path, t)?;
                let n = path.segments().count();
                // A restricted path has a one-sided derivative at an endpoint.
                // At a full closed seam, both endpoint representations must
                // instead agree, as at any interior join.
                if derivative && t == self.domain[1] && u == 0. && i > 0 {
                    i -= 1;
                    seg = path.segments().nth(i)?;
                    u = 1.;
                }
                let tangent = |seg: PathSeg, u: f64| match seg {
                    PathSeg::Line(v) => vector(v.deriv().eval(u).to_vec2()),
                    PathSeg::Quad(v) => vector(v.deriv().eval(u).to_vec2()),
                    PathSeg::Cubic(v) => vector(v.deriv().eval(u).to_vec2()),
                };
                let d = tangent(seg, u);
                let same_direction = |a: Point, b: Point| {
                    norm(a) > 0.
                        && norm(b) > 0.
                        && cross(a, b).abs() <= 1e-10 * norm(a) * norm(b)
                        && a.0 * b.0 + a.1 * b.1 > 0.
                };
                if derivative {
                    if u == 0. && i > 0 && t > self.domain[0] {
                        let prior = tangent(path.segments().nth(i - 1)?, 1.);
                        if !same_direction(prior, d) {
                            return None;
                        }
                    }
                    let closed = matches!(path.elements().last(), Some(kurbo::PathEl::ClosePath));
                    if closed && self.domain == [0., n as f64] && (t == 0. || t == n as f64) {
                        let first = tangent(path.segments().next()?, 0.);
                        let last = tangent(path.segments().last()?, 1.);
                        if !same_direction(first, last) {
                            return None;
                        }
                    }
                }
                (xy(seg.eval(u)), d)
            }
            CurveBody::Circle(c) => {
                let (s, co) = t.sin_cos();
                (
                    add(c.center, (c.radius * co, c.radius * s)),
                    (-c.radius * s, c.radius * co),
                )
            }
            CurveBody::Line([a, b]) => {
                let d = sub(*b, *a);
                (add(*a, mul(d, t)), d)
            }
            CurveBody::Ellipse {
                coordinates,
                center,
                u,
                v,
            } => {
                let (s, c) = t.sin_cos();
                let p = add(*center, add(mul(*u, c), mul(*v, s)));
                let d = add(mul(*u, -s), mul(*v, c));
                (
                    coordinates.map(p),
                    (d.0 * coordinates.scale[0], d.1 * coordinates.scale[1]),
                )
            }
        };
        (finite(p) && finite(d)).then_some((p, d))
    }
    /// Finite interval screen (not inferred from display samples).
    pub fn enclosure(&self, limits: [f64; 2]) -> Option<[Point; 2]> {
        if !limits.into_iter().all(|t| self.contains(t)) {
            return None;
        }
        if limits[0] == limits[1] {
            let p = self.point(limits[0])?;
            return Some([p, p]);
        }
        match &self.body {
            CurveBody::Expressions {
                coordinates: cs,
                expression,
                values,
                functions,
            } => {
                let enc = |expr: &Expr, local: &str| {
                    let (status, bounds) = expr.enclosure_with_functions(
                        local,
                        limits,
                        |s| values.get(s).copied(),
                        |s| functions.get(s).cloned(),
                    );
                    (status == Continuity::Continuous)
                        .then_some(bounds)
                        .flatten()
                };
                let [x, y] = match expression {
                    ExpressionCurve::Explicit(e) => [limits, enc(e, "x")?],
                    ExpressionCurve::Parametric(x, y) => [enc(x, "t")?, enc(y, "t")?],
                    ExpressionCurve::Polar(r) => polar_enclosure(enc(r, "theta")?, limits)?,
                };
                let x = scaled_range(x, cs.scale[0], cs.origin.0);
                let y = scaled_range(y, cs.scale[1], cs.origin.1);
                Some([(x[0], y[0]), (x[1], y[1])])
            }
            CurveBody::Path(_) => {
                let p = self.exact_subpath(limits)?;
                let b = p.bounding_box();
                Some([(b.x0, b.y0), (b.x1, b.y1)])
            }
            CurveBody::Line(_) => {
                let a = self.point(limits[0])?;
                let b = self.point(limits[1])?;
                let x = interval(a.0, b.0);
                let y = interval(a.1, b.1);
                Some([(x[0], y[0]), (x[1], y[1])])
            }
            CurveBody::Circle(c) => {
                let [x, y] = polar_enclosure([c.radius, c.radius], limits)?;
                let x = scaled_range(x, 1., c.center.0);
                let y = scaled_range(y, 1., c.center.1);
                Some([(x[0], y[0]), (x[1], y[1])])
            }
            CurveBody::Ellipse {
                coordinates,
                center,
                u,
                v,
            } => {
                let [c, s] = polar_enclosure([1., 1.], limits)?;
                let x = radd([center.0; 2], radd(rscale(c, u.0), rscale(s, v.0)));
                let y = radd([center.1; 2], radd(rscale(c, u.1), rscale(s, v.1)));
                let x = scaled_range(x, coordinates.scale[0], coordinates.origin.0);
                let y = scaled_range(y, coordinates.scale[1], coordinates.origin.1);
                Some([(x[0], y[0]), (x[1], y[1])])
            }
        }
        .filter(|[a, b]| finite(*a) && finite(*b) && a.0 <= b.0 && a.1 <= b.1)
    }
    /// Exact native polynomial subsegments, preserving segment order and degree.
    pub fn exact_subpath(&self, limits: [f64; 2]) -> Option<BezPath> {
        let CurveBody::Path(path) = &self.body else {
            return None;
        };
        if !(limits[0] < limits[1] && limits.into_iter().all(|t| self.contains(t))) {
            return None;
        }
        let mut out = BezPath::new();
        for (i, seg) in path.segments().enumerate() {
            let start = (limits[0] - i as f64).clamp(0., 1.);
            let end = (limits[1] - i as f64).clamp(0., 1.);
            if start >= end {
                continue;
            }
            let seg = seg.subsegment(start..end);
            if out.elements().is_empty() {
                out.move_to(seg.start());
            }
            match seg {
                PathSeg::Line(v) => out.line_to(v.p1),
                PathSeg::Quad(v) => out.quad_to(v.p1, v.p2),
                PathSeg::Cubic(v) => out.curve_to(v.p1, v.p2, v.p3),
            }
        }
        (!out.elements().is_empty()).then_some(out)
    }
    /// Restrict the analytic domain and build bounded render geometry.
    /// Polynomial paths retain exact native segments. Other curves are
    /// approximated by conservative interval-checked world-space chords.
    pub fn drawing_resolution(&self) -> Option<f64> {
        if matches!(self.body, CurveBody::Path(_) | CurveBody::Line(_)) {
            return Some(0.);
        }
        let [lo, hi] = self.enclosure(self.domain)?;
        let extent = norm(sub(hi, lo));
        extent.is_finite().then(|| (extent * 0.0005).max(1e-6))
    }
    pub fn drawing_path(&self) -> Option<BezPath> {
        let usable = |path: &BezPath| {
            let b = path.bounding_box();
            [b.x0, b.y0, b.x1, b.y1].into_iter().all(f64::is_finite)
                && (b.width() > 0. || b.height() > 0.)
        };
        if matches!(self.body, CurveBody::Path(_)) {
            return self.exact_subpath(self.domain).filter(usable);
        }
        let a = self.point(self.domain[0])?;
        let b = self.point(self.domain[1])?;
        let mut path = BezPath::new();
        path.move_to(a);
        if matches!(self.body, CurveBody::Line(_)) {
            path.line_to(b);
            return Some(path).filter(usable);
        }
        let mut pending = vec![(self.domain, a, b, 0u8)];
        let mut tries = 0;
        let tolerance = self.drawing_resolution()?;
        while let Some((r, a, b, depth)) = pending.pop() {
            tries += 1;
            if tries > 16384 {
                return None;
            }
            let bounds = self.enclosure(r);
            let chord = sub(b, a);
            let length = norm(chord);
            let acceptable = bounds.is_some_and(|[lo, hi]| {
                let corners = [lo, hi, (lo.0, hi.1), (hi.0, lo.1)];
                // Bounding box distance to the actual chord segment; conservative
                // even for a loop that returns to the same endpoint.
                corners.into_iter().all(|p| {
                    let v = sub(p, a);
                    let u = if length > 0. {
                        ((v.0 * chord.0 + v.1 * chord.1) / (length * length)).clamp(0., 1.)
                    } else {
                        0.
                    };
                    norm(sub(v, mul(chord, u))) <= tolerance
                })
            });
            if acceptable {
                path.line_to(b);
                if path.elements().len() > 8193 {
                    return None;
                }
                continue;
            }
            if depth >= 20 {
                return None;
            }
            let m = r[0].midpoint(r[1]);
            let mid = self.point(m)?;
            pending.push(([m, r[1]], mid, b, depth + 1));
            pending.push(([r[0], m], a, mid, depth + 1));
        }
        Some(path).filter(usable)
    }
    /// A local crossing specified by two parameter seeds. A safeguarded
    /// Newton solve accepts only a residual-checked transverse root; proximity
    /// or a display-segment crossing is never sufficient.
    pub fn crossing(&self, other: &Self, seeds: [f64; 2]) -> Option<(Point, [f64; 2], f64)> {
        if !self.contains(seeds[0]) || !other.contains(seeds[1]) {
            return None;
        }
        let mut t = seeds;
        for _ in 0..40 {
            let (a, da) = self.jet(t[0])?;
            let (b, db) = other.jet(t[1])?;
            let residual = sub(a, b);
            let err = norm(residual);
            let det = cross(da, db);
            let scale = norm(da) * norm(db);
            if !scale.is_finite() || scale == 0. || det.abs() <= 1e-9 * scale {
                return None;
            }
            let du = -cross(residual, db) / det;
            let dv = -cross(residual, da) / det;
            let tol =
                1e-11 + 32. * f64::EPSILON * a.0.abs().max(a.1.abs()).max(b.0.abs()).max(b.1.abs());
            if err <= tol && (du.abs() * norm(da)).max(dv.abs() * norm(db)) <= tol * 4. {
                if self.verify_crossing(other, t, da, db) {
                    return Some((mul(add(a, b), 0.5), t, err));
                }
                return None;
            }
            let mut step = 1.;
            let mut accepted = false;
            for _ in 0..16 {
                let candidate = [t[0] + du * step, t[1] + dv * step];
                if let (Some(p), Some(q)) = (self.point(candidate[0]), other.point(candidate[1])) {
                    if norm(sub(p, q)) < err
                        && self.enclosure(interval(t[0], candidate[0])).is_some()
                        && other.enclosure(interval(t[1], candidate[1])).is_some()
                    {
                        t = candidate;
                        accepted = true;
                        break;
                    }
                }
                step *= 0.5;
            }
            if !accepted {
                return None;
            }
        }
        None
    }
}

/// Evaluated implicit field, including analytic conics expressed in their
/// original local coefficients rather than a sampled contour.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldGeometry {
    pub coordinates: CoordinateSystem,
    pub expression: Expr,
    pub values: BTreeMap<String, f64>,
    pub functions: BTreeMap<String, Arc<BoundFunction>>,
}
impl FieldGeometry {
    pub fn from_conic(cs: CoordinateSystem, c: crate::Conic) -> Option<Self> {
        use crate::{ConicClass, ConicForm};
        if matches!(
            c.class,
            ConicClass::Uncertain | ConicClass::WholePlane | ConicClass::Empty | ConicClass::Point
        ) {
            return None;
        }
        let mut values = BTreeMap::new();
        let exp = if c.form == ConicForm::General {
            let scale = c.parameters.iter().map(|x| x.abs()).fold(0., f64::max);
            if scale == 0. {
                return None;
            }
            for (n, v) in ["a", "b", "c", "d", "e0", "f0"]
                .into_iter()
                .zip(c.parameters)
            {
                values.insert(n.into(), v / scale);
            }
            "a*x^2+b*x*y+c*y^2+d*x+e0*y+f0"
        } else {
            let [h, k, a, b, theta, _] = c.parameters;
            let theta = if c.form == ConicForm::Parabola {
                b
            } else {
                theta
            };
            let (sn, co) = theta.sin_cos();
            for (n, v) in [
                ("h", h),
                ("k", k),
                ("a", a),
                ("b", b),
                ("sn", sn),
                ("co", co),
            ] {
                values.insert(n.into(), v);
            }
            match c.form {
                ConicForm::Ellipse => "(((x-h)*co+(y-k)*sn)/a)^2+((-(x-h)*sn+(y-k)*co)/b)^2-1",
                ConicForm::Hyperbola => "(((x-h)*co+(y-k)*sn)/a)^2-((-(x-h)*sn+(y-k)*co)/b)^2-1",
                ConicForm::Parabola => "(-(x-h)*sn+(y-k)*co)^2-4*a*((x-h)*co+(y-k)*sn)",
                _ => unreachable!(),
            }
        };
        Some(Self {
            coordinates: cs,
            expression: Expr::parse_with_calls(exp).ok()?,
            values,
            functions: BTreeMap::new(),
        })
    }
    fn local(&self, p: Point) -> Option<Point> {
        let cs = self.coordinates;
        let q = (
            (p.0 - cs.origin.0) / cs.scale[0],
            (p.1 - cs.origin.1) / cs.scale[1],
        );
        (finite(q)
            && (cs.x_range[0] - 1e-12..=cs.x_range[1] + 1e-12).contains(&q.0)
            && (cs.y_range[0] - 1e-12..=cs.y_range[1] + 1e-12).contains(&q.1))
        .then_some(q)
    }
    fn value(&self, p: Point) -> Option<f64> {
        let (x, y) = self.local(p)?;
        self.expression
            .eval_local_with_functions(
                "x",
                x,
                |n| {
                    if n == "y" {
                        Some(y)
                    } else {
                        self.values.get(n).copied()
                    }
                },
                |n| self.functions.get(n).cloned(),
            )
            .ok()
    }
    pub fn jet(&self, p: Point) -> Option<(f64, Point)> {
        let (x, y) = self.local(p)?;
        let (v, dx) = self.expression.derivative(
            "x",
            x,
            |n| {
                if n == "y" {
                    Some(y)
                } else {
                    self.values.get(n).copied()
                }
            },
            |n| self.functions.get(n).cloned(),
        )?;
        let (_, dy) = self.expression.derivative(
            "y",
            y,
            |n| {
                if n == "x" {
                    Some(x)
                } else {
                    self.values.get(n).copied()
                }
            },
            |n| self.functions.get(n).cloned(),
        )?;
        let g = (
            dx / self.coordinates.scale[0],
            dy / self.coordinates.scale[1],
        );
        (finite(g) && norm(g) > 0.).then_some((v, g))
    }
    fn screen(&self, bounds: [Point; 2]) -> bool {
        let [a, b] = bounds;
        let (Some(a), Some(b)) = (self.local(a), self.local(b)) else {
            return false;
        };
        let (status, _) = self.expression.enclosure_box_with_functions(
            [a.0, b.0],
            [a.1, b.1],
            |n| self.values.get(n).copied(),
            |n| self.functions.get(n).cloned(),
        );
        status == Continuity::Continuous
    }
    pub fn tangent_at(&self, p: Point) -> Option<[Point; 2]> {
        let (v, g) = self.jet(p)?;
        let n = norm(g);
        let tol = 1e-11 + 32. * f64::EPSILON * p.0.abs().max(p.1.abs());
        if v.abs() / n > tol {
            return None;
        }
        self.normal_witness(p, g)?;
        let d = (-g.1 / n, g.0 / n);
        let b = add(p, d);
        (p != b).then_some([p, b])
    }
    /// Explicit finite sign-changing bracket with domain/continuity screening,
    /// bisection, transverse gradient and world-space residual verification.
    pub fn crossing(&self, curve: &CurveGeometry, mut r: [f64; 2]) -> Option<(Point, f64, f64)> {
        if !(r[0] < r[1]
            && r.into_iter().all(|t| curve.contains(t))
            && self.screen(curve.enclosure(r)?))
        {
            return None;
        }
        let mut a = self.value(curve.point(r[0])?)?;
        let b = self.value(curve.point(r[1])?)?;
        if a != 0. && b != 0. && a.signum() == b.signum() {
            return None;
        }
        let mut t = if a == 0. {
            r[0]
        } else if b == 0. {
            r[1]
        } else {
            r[0].midpoint(r[1])
        };
        if a != 0. && b != 0. {
            for _ in 0..80 {
                t = r[0].midpoint(r[1]);
                let v = self.value(curve.point(t)?)?;
                if v == 0. || t == r[0] || t == r[1] {
                    break;
                }
                if v.signum() == a.signum() {
                    r[0] = t;
                    a = v;
                } else {
                    r[1] = t;
                }
            }
        }
        let (p, d) = curve.jet(t)?;
        let (v, g) = self.jet(p)?;
        let scale = norm(d) * norm(g);
        let dot = d.0.mul_add(g.0, d.1 * g.1);
        if !scale.is_finite() || scale == 0. || dot.abs() <= 1e-9 * scale {
            return None;
        }
        let residual = v.abs() / norm(g);
        let tol = 1e-11 + 32. * f64::EPSILON * p.0.abs().max(p.1.abs());
        if residual > tol {
            return None;
        }
        self.crossing_witness(curve, t)?;
        Some((p, t, residual))
    }
}
