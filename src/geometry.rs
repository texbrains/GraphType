pub type Point = (f64, f64);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub center: Point,
    pub radius: f64,
}

// Applied to normalized directions and length ratios, never world distances.
const EPS: f64 = 1e-12;

fn delta(a: Point, b: Point) -> Point {
    (b.0 - a.0, b.1 - a.1)
}

fn dot(a: Point, b: Point) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

fn cross(a: Point, b: Point) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn left(u: Point) -> Point {
    (-u.1, u.0)
}

fn offset(p: Point, u: Point, distance: f64) -> Point {
    (p.0 + distance * u.0, p.1 + distance * u.1)
}

fn unit(u: Point) -> Option<Point> {
    let length = u.0.hypot(u.1);
    (length > 0. && length.is_finite()).then(|| (u.0 / length, u.1 / length))
}

fn through(p: Point, u: Point) -> [Point; 2] {
    // Preserve the direction when the anchor is far from the origin.
    [p, offset(p, u, p.0.abs().max(p.1.abs()).max(1.))]
}

/// Oriented supporting line. Only intersections use the finite extent.
#[derive(Clone, Copy)]
pub(crate) struct Axis {
    origin: Point,
    direction: Point,
    extent: Option<f64>,
}

impl Axis {
    pub fn new([a, b]: [Point; 2], bounded: bool) -> Option<Self> {
        let vector = delta(a, b);
        Some(Self {
            origin: a,
            direction: unit(vector)?,
            extent: bounded.then(|| vector.0.hypot(vector.1)),
        })
    }

    pub fn through(self, p: Point, perpendicular: bool) -> [Point; 2] {
        let u = self.direction;
        through(p, if perpendicular { left(u) } else { u })
    }

    pub fn foot(self, p: Point) -> Point {
        offset(
            self.origin,
            self.direction,
            dot(delta(self.origin, p), self.direction),
        )
    }

    fn contains(self, t: f64) -> bool {
        self.extent
            .is_none_or(|length| t >= -EPS * length && t <= (1. + EPS) * length)
    }

    pub(crate) fn contains_point(self, p: Point) -> bool {
        let v = delta(self.origin, p);
        let scale = v.0.hypot(v.1).max(self.extent.unwrap_or(0.));
        let roundoff = 32.
            * f64::EPSILON
            * p.0
                .abs()
                .max(p.1.abs())
                .max(self.origin.0.abs())
                .max(self.origin.1.abs());
        cross(v, self.direction).abs() <= (8. * EPS * scale).max(roundoff)
            && self.contains(dot(v, self.direction))
    }

    pub fn intersect(self, other: Self) -> Option<Point> {
        let determinant = cross(self.direction, other.direction);
        if determinant.abs() <= EPS {
            return None;
        }
        let v = delta(self.origin, other.origin);
        let t = cross(v, other.direction) / determinant;
        let s = cross(v, self.direction) / determinant;
        (self.contains(t) && other.contains(s)).then(|| offset(self.origin, self.direction, t))
    }

    pub fn intersect_circle(self, circle: Circle, branch: u8) -> Option<Point> {
        let relative = delta(self.origin, circle.center);
        let along = dot(relative, self.direction);
        let distance = cross(self.direction, relative).abs();
        let half = half_chord(circle.radius, distance)?;
        // Count only the roots that lie on the actual segment, in its direction.
        [along - half, along + half]
            .into_iter()
            .take(if half == 0. { 1 } else { 2 })
            .filter(|&s| self.contains(s))
            .nth(usize::from(branch - 1))
            .map(|s| offset(self.origin, self.direction, s))
    }
}

fn half_chord(radius: f64, distance: f64) -> Option<f64> {
    let ratio = distance / radius;
    if ratio > 1. + EPS {
        None
    } else if ratio >= 1. - EPS {
        Some(0.)
    } else {
        Some(radius * ((1. - ratio) * (1. + ratio)).sqrt())
    }
}

impl Circle {
    pub(crate) fn contains_point(self, p: Point) -> bool {
        let v = delta(self.center, p);
        let roundoff = 32.
            * f64::EPSILON
            * p.0
                .abs()
                .max(p.1.abs())
                .max(self.center.0.abs())
                .max(self.center.1.abs());
        (v.0.hypot(v.1) - self.radius).abs() <= (8. * EPS * self.radius).max(roundoff)
    }

    pub(crate) fn intersect(self, other: Self, branch: u8) -> Option<Point> {
        let v = delta(self.center, other.center);
        let u = unit(v)?;
        let d = v.0.hypot(v.1);
        let (small, large, axis) = if self.radius <= other.radius {
            (self, other, u)
        } else {
            (other, self, (-u.0, -u.1))
        };
        let (r, s) = (small.radius, large.radius);
        // At internal tangency the radius difference can be tiny compared
        // with the rounding error in either radius. Classify before dividing by d.
        let tolerance = (EPS * r).max(16. * f64::EPSILON * s);
        let gap = d - s;
        if d <= tolerance || gap.abs() > r + tolerance {
            return None;
        }
        if (gap.abs() - r).abs() <= tolerance {
            return (branch == 1).then(|| offset(small.center, axis, r.copysign(gap)));
        }
        // Work on the smaller circle. Factor the closest pair of squared lengths.
        let along = if d < r {
            0.5 * (d + (r - s) / d * (r + s))
        } else {
            0.5 * (gap * (1. + s / d) + r / d * r)
        };
        let half = half_chord(r, along.abs())?;
        if half == 0. && branch == 2 {
            return None;
        }
        let foot = offset(small.center, axis, along);
        Some(offset(
            foot,
            left(u),
            if branch == 1 { half } else { -half },
        ))
    }

    pub(crate) fn tangent(self, p: Point, branch: u8) -> Option<[Point; 2]> {
        let v = delta(self.center, p);
        let radial = unit(v)?;
        let distance = v.0.hypot(v.1);
        let length = half_chord(distance, self.radius)?;
        if length == 0. && branch == 2 {
            return None;
        }
        let side = if branch == 1 { 1. } else { -1. };
        let along = -length / distance;
        let across = side * self.radius / distance;
        let direction = offset((along * radial.0, along * radial.1), left(radial), across);
        Some(through(p, direction))
    }
}

pub(crate) struct Angle {
    a: Point,
    b: Point,
    vertex: Point,
}

impl Angle {
    pub fn new([a, vertex, b]: [Point; 3]) -> Option<Self> {
        let a = unit(delta(vertex, a))?;
        let b = unit(delta(vertex, b))?;
        (cross(a, b).abs() > EPS).then_some(Self { a, b, vertex })
    }

    pub fn is_right(&self) -> bool {
        dot(self.a, self.b).abs() <= EPS
    }

    pub fn degrees(&self) -> f64 {
        cross(self.a, self.b)
            .abs()
            .atan2(dot(self.a, self.b))
            .to_degrees()
    }

    pub fn bisector(&self) -> [Point; 2] {
        // Near a straight angle the sum loses precision. Rotate the difference.
        let (a, b) = (self.a, self.b);
        let direction = if dot(a, b) >= 0. {
            (a.0 + b.0, a.1 + b.1)
        } else if cross(a, b) > 0. {
            left(delta(b, a))
        } else {
            left(delta(a, b))
        };
        through(self.vertex, direction)
    }
}

/// Returns the incircle and circumcircle of a nondegenerate triangle.
pub fn circles([a, b, c]: [Point; 3]) -> Option<(Circle, Circle)> {
    let (ux, uy) = (b.0 - a.0, b.1 - a.1);
    let (vx, vy) = (c.0 - a.0, c.1 - a.1);
    let ab = ux.hypot(uy);
    let ac = vx.hypot(vy);
    let bc = (c.0 - b.0).hypot(c.1 - b.1);
    let scale = ab.max(ac).max(bc);
    if scale == 0.0 {
        return None;
    }

    // In longest-side units the absolute cross product is the shortest altitude.
    let (ux, uy) = (ux / scale, uy / scale);
    let (vx, vy) = (vx / scale, vy / scale);
    let cross = ux * vy - uy * vx;
    if cross.abs() <= f64::EPSILON.sqrt() {
        return None;
    }

    let perimeter = ab + ac + bc;
    let (wb, wc) = (ac / perimeter, ab / perimeter);
    let inner = Circle {
        center: (
            a.0 + scale * (wb * ux + wc * vx),
            a.1 + scale * (wb * uy + wc * vy),
        ),
        radius: scale * (cross.abs() * (scale / perimeter)),
    };

    // The perpendicular bisectors give u·offset = |u|²/2 and v·offset = |v|²/2.
    let u2 = ux * ux + uy * uy;
    let v2 = vx * vx + vy * vy;
    let dx = scale * ((u2 * vy - v2 * uy) / (2.0 * cross));
    let dy = scale * ((v2 * ux - u2 * vx) / (2.0 * cross));
    let outer = Circle {
        center: (a.0 + dx, a.1 + dy),
        radius: dx.hypot(dy),
    };
    Some((inner, outer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translated_right_triangle_in_both_orientations() {
        let (a, b, c) = ((9999.0, -9999.0), (9996.0, -9999.0), (9999.0, -9995.0));
        for points in [[a, b, c], [a, c, b], [b, c, a], [c, a, b]] {
            let (inner, outer) = circles(points).unwrap();
            assert_eq!(inner.center, (9998.0, -9998.0));
            assert!((inner.radius - 1.0).abs() < 1e-14);
            assert_eq!(outer.center, (9997.5, -9997.0));
            assert!((outer.radius - 2.5).abs() < 1e-14);
        }
    }

    #[test]
    fn degeneracy_is_relative_to_side_length() {
        let origin = (0.0, 0.0);
        assert!(circles([origin; 3]).is_none());
        for s in [1e-200, 1.0, 1e4] {
            let b = (s, 0.0);
            for c in [b, (0.5 * s, 0.0), (0.5 * s, s * 1e-12)] {
                assert!(circles([origin, b, c]).is_none());
            }
            let (_, outer) = circles([origin, b, (0.0, s)]).unwrap();
            assert!((outer.radius / s - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-14);
        }
    }

    #[test]
    fn intersections_resolve_a_small_circle_near_a_large_rim_in_both_orders() {
        for scale in [1e-100, 1., 1e90] {
            let big = Circle {
                center: (0., 0.),
                radius: scale * 1e8,
            };
            let small = Circle {
                center: (big.radius, 0.),
                radius: scale,
            };
            for (first, second, sign) in [(big, small, 1.), (small, big, -1.)] {
                for branch in [1, 2] {
                    let (x, y) = first.intersect(second, branch).unwrap();
                    assert!((x / big.radius - 1.).abs() < 1e-14);
                    let expected = if branch == 1 { sign } else { -sign };
                    assert!((y / scale - expected).abs() < 1e-12);
                }
            }
        }
    }
}
