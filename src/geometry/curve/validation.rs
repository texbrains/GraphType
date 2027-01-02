//! Local bounded verification of regular curve operations.
use super::*;

impl CurveGeometry {
    /// Velocity enclosure on a finite parameter range. A box containing a
    /// nonsmooth operation has no derivative enclosure, even if a pointwise
    /// evaluation rounded to one side of a cusp.
    pub(super) fn velocity(&self, r: Range) -> Option<Velocity> {
        if !r.into_iter().all(|t| self.contains(t)) || r[0] > r[1] {
            return None;
        }
        let v = match &self.body {
            CurveBody::Expressions {
                coordinates: cs,
                expression,
                values,
                functions,
            } => {
                let d = |e: &Expr, n: &str| {
                    e.derivative_range(
                        n,
                        r,
                        |s| values.get(s).copied(),
                        |s| functions.get(s).cloned(),
                    )
                };
                let result = match expression {
                    ExpressionCurve::Explicit(e) => [[1., 1.], d(e, "x")?],
                    ExpressionCurve::Parametric(x, y) => [d(x, "t")?, d(y, "t")?],
                    ExpressionCurve::Polar(e) => {
                        let (status, range) = e.enclosure_with_functions(
                            "theta",
                            r,
                            |s| values.get(s).copied(),
                            |s| functions.get(s).cloned(),
                        );
                        if status != Continuity::Continuous {
                            return None;
                        }
                        let [x, y] = polar_enclosure(range?, r)?;
                        let [dx, dy] = polar_enclosure(d(e, "theta")?, r)?;
                        [rsub(dx, y), radd(dy, x)]
                    }
                };
                [
                    rscale(result[0], cs.scale[0]),
                    rscale(result[1], cs.scale[1]),
                ]
            }
            CurveBody::Path(path) => {
                let mut total: Option<Velocity> = None;
                for (i, seg) in path.segments().enumerate() {
                    let a = (r[0] - i as f64).max(0.);
                    let b = (r[1] - i as f64).min(1.);
                    if a >= b {
                        continue;
                    }
                    let v = match seg {
                        PathSeg::Line(l) => hull([l.deriv().eval(0.)]),
                        PathSeg::Quad(q) => {
                            let d = q.deriv().subsegment(a..b);
                            hull([d.p0, d.p1])
                        }
                        PathSeg::Cubic(c) => {
                            let d = c.deriv().subsegment(a..b);
                            hull([d.p0, d.p1, d.p2])
                        }
                    };
                    total = Some(total.map_or(v, |w| {
                        [
                            [v[0][0].min(w[0][0]), v[0][1].max(w[0][1])],
                            [v[1][0].min(w[1][0]), v[1][1].max(w[1][1])],
                        ]
                    }));
                    // Check joins, not just their bounding velocity hull.
                    let join = i as f64;
                    if r[0] < join && join < r[1] {
                        self.jet(join)?;
                    }
                }
                total?
            }
            CurveBody::Line([a, b]) => {
                let d = sub(*b, *a);
                [
                    [d.0.next_down(), d.0.next_up()],
                    [d.1.next_down(), d.1.next_up()],
                ]
            }
            CurveBody::Circle(c) => {
                let [x, y] = polar_enclosure([c.radius, c.radius], r)?;
                [rneg(y), x]
            }
            CurveBody::Ellipse {
                coordinates: cs,
                u,
                v,
                ..
            } => {
                let [c, s] = polar_enclosure([1., 1.], r)?;
                [
                    rscale(radd(rscale(s, -u.0), rscale(c, v.0)), cs.scale[0]),
                    rscale(radd(rscale(s, -u.1), rscale(c, v.1)), cs.scale[1]),
                ]
            }
        };
        v.into_iter().flatten().all(f64::is_finite).then_some(v)
    }
    pub fn regular_jet(&self, t: f64) -> Option<(Point, Point)> {
        let jet = self.jet(t)?;
        let h = local_radius(t);
        let r = [(t - h).max(self.domain[0]), (t + h).min(self.domain[1])];
        let v = self.velocity(r)?;
        nonzero(v).then_some(jet)
    }

    // Local Krawczyk inclusion test: the rounded Newton candidate is not
    // evidence that a root exists. Enclose the full Jacobian and require the
    // preconditioned fixed point map to map an interior box strictly into
    // itself with norm < 1. This establishes a local regular isolated root
    // under our bounded numeric enclosure policy, not global enumeration.
    pub(super) fn verify_crossing(&self, other: &Self, t: [f64; 2], da: Point, db: Point) -> bool {
        let check = || -> Option<()> {
            let det = cross(da, db);
            let inv = [[db.1 / det, -db.0 / det], [da.1 / det, -da.0 / det]];
            let radius = |c: &Self, u: f64| {
                local_radius(u).min(0.49 * (u - c.domain[0]).min(c.domain[1] - u))
            };
            let h = [radius(self, t[0]), radius(other, t[1])];
            if h.into_iter().any(|h| h <= 0. || !h.is_finite()) {
                return None;
            }
            let box_for = |k: usize| [t[k] - h[k], t[k] + h[k]];
            let x = [box_for(0), box_for(1)];
            if (0..2).any(|k| !(x[k][0] < t[k] && t[k] < x[k][1])) {
                return None;
            }
            let a = self.velocity(x[0])?;
            let b = other.velocity(x[1])?;
            if !excludes_zero(rsub(rmul(a[0], b[1]), rmul(a[1], b[0]))) {
                return None;
            }
            let j = [[a[0], rneg(b[0])], [a[1], rneg(b[1])]];
            let a = self.enclosure([t[0].next_down(), t[0].next_up()])?;
            let b = other.enclosure([t[1].next_down(), t[1].next_up()])?;
            // Account for mapping and primitive evaluation rounding even
            // when an individual point or path enclosure is degenerate.
            let magnitude = [a[0], a[1], b[0], b[1]]
                .into_iter()
                .map(norm)
                .fold(0., f64::max);
            let margin = (64. * f64::EPSILON * magnitude).max(f64::MIN_POSITIVE);
            let f = [
                radd(rsub([a[0].0, a[1].0], [b[0].0, b[1].0]), [-margin, margin]),
                radd(rsub([a[0].1, a[1].1], [b[0].1, b[1].1]), [-margin, margin]),
            ];
            let offsets = [rsub(x[0], [t[0], t[0]]), rsub(x[1], [t[1], t[1]])];
            for k in 0..2 {
                let cf = |v: [Range; 2]| radd(rscale(v[0], inv[k][0]), rscale(v[1], inv[k][1]));
                let mut correction = rneg(cf(f));
                let mut contraction = 0.;
                for l in 0..2 {
                    let m = rsub([f64::from(k == l); 2], cf([j[0][l], j[1][l]]));
                    contraction += m[0].abs().max(m[1].abs()) * h[l] / h[k];
                    correction = radd(correction, rmul(m, offsets[l]));
                }
                if !contraction.is_finite()
                    || contraction >= 1.
                    || !((x[k][0] - t[k]).next_up() < correction[0]
                        && correction[1] < (x[k][1] - t[k]).next_down())
                {
                    return None;
                }
            }
            Some(())
        };
        check().is_some()
    }
}

impl FieldGeometry {
    fn gradient_enclosure(&self, bounds: [Point; 2]) -> Option<Velocity> {
        let [a, b] = bounds;
        let a = self.local(a)?;
        let b = self.local(b)?;
        let x = [a.0.next_down(), b.0.next_up()];
        let y = [a.1.next_down(), b.1.next_up()];
        let f = |n: &str| self.functions.get(n).cloned();
        let dx = self.expression.derivative_range_with(
            "x",
            x,
            |n| {
                if n == "y" {
                    Some(y)
                } else {
                    self.values.get(n).map(|v| [*v; 2])
                }
            },
            f,
        )?;
        let dy = self.expression.derivative_range_with(
            "y",
            y,
            |n| {
                if n == "x" {
                    Some(x)
                } else {
                    self.values.get(n).map(|v| [*v; 2])
                }
            },
            f,
        )?;
        Some([
            rscale(dx, 1. / self.coordinates.scale[0]),
            rscale(dy, 1. / self.coordinates.scale[1]),
        ])
    }
    fn sign_on(&self, bounds: [Point; 2]) -> Option<bool> {
        let [a, b] = bounds;
        let a = self.local(a)?;
        let b = self.local(b)?;
        let (status, r) = self.expression.enclosure_box_with_functions(
            [a.0.next_down(), b.0.next_up()],
            [a.1.next_down(), b.1.next_up()],
            |n| self.values.get(n).copied(),
            |n| self.functions.get(n).cloned(),
        );
        if status != Continuity::Continuous {
            return None;
        }
        let r = r?;
        excludes_zero(r).then_some(r[0] > 0.)
    }
    pub(super) fn normal_witness(&self, p: Point, g: Point) -> Option<()> {
        let cs = self.coordinates;
        let q = self.local(p)?;
        let h = local_radius(q.0.abs().max(q.1.abs())) * cs.scale[0].min(cs.scale[1]);
        let d = mul(g, h / norm(g));
        let a = sub(p, d);
        let b = add(p, d);
        let bounds = [(a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1))];
        let gradient = self.gradient_enclosure(bounds)?;
        let directional = radd(rscale(gradient[0], d.0), rscale(gradient[1], d.1));
        if !excludes_zero(directional) || self.sign_on([a, a])? == self.sign_on([b, b])? {
            return None;
        }
        Some(())
    }
    pub(super) fn crossing_witness(&self, c: &CurveGeometry, t: f64) -> Option<()> {
        let h = local_radius(t).min(0.49 * (t - c.domain[0]).min(c.domain[1] - t));
        if h <= 0. {
            return None;
        }
        let r = [t - h, t + h];
        let d = c.velocity(r)?;
        let gradient = self.gradient_enclosure(c.enclosure(r)?)?;
        let dot = radd(rmul(d[0], gradient[0]), rmul(d[1], gradient[1]));
        if !excludes_zero(dot) {
            return None;
        }
        let sa = self.sign_on(c.enclosure([r[0].next_down(), r[0].next_up()])?)?;
        let sb = self.sign_on(c.enclosure([r[1].next_down(), r[1].next_up()])?)?;
        (sa != sb).then_some(())
    }
}
