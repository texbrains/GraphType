//! Directed supporting lines and bounded segment intersections.
use super::circle::half_chord;
use super::{cross, delta, dot, left, offset, through, unit, Circle, Point, EPS};

/// A certified nonzero direction cross even below the ordinary intersection
/// angle tolerance. Used only when the exact common endpoint is already known;
/// no ill-conditioned intersection solve is needed.
fn confidently_noncollinear(a: Point, b: Point) -> bool {
    let scale_a = a.0.abs().max(a.1.abs());
    let scale_b = b.0.abs().max(b.1.abs());
    let a = (a.0 / scale_a, a.1 / scale_a);
    let b = (b.0 / scale_b, b.1 / scale_b);
    let magnitude = (a.0 * b.1).abs() + (a.1 * b.0).abs();
    cross(a, b).abs() > 8. * f64::EPSILON * magnitude
}

/// Oriented supporting line. Only intersections use the finite extent.
#[derive(Clone, Copy)]
pub(crate) struct Axis {
    origin: Point,
    end: Point,
    direction: Point,
    extent: Option<f64>,
}

impl Axis {
    pub fn new([a, b]: [Point; 2], bounded: bool) -> Option<Self> {
        let vector = delta(a, b);
        Some(Self {
            origin: a,
            end: b,
            direction: unit(vector)?,
            extent: bounded.then(|| vector.0.hypot(vector.1)),
        })
    }

    pub fn through(self, p: Point, perpendicular: bool) -> [Point; 2] {
        let u = self.direction;
        through(p, if perpendicular { left(u) } else { u })
    }

    /// Bisect two directed supporting lines independently of any triangle chamber.
    /// Branch 1 equates signed perpendicular distances, branch 2 negates them.
    /// The intersection vertex must be unique, even for unbounded supports.
    pub fn directed_bisector(self, other: Self, branch: u8) -> Option<[Point; 2]> {
        let (a, b) = (self.direction, other.direction);
        let determinant = cross(a, b);
        if determinant.abs() <= EPS {
            return None;
        }
        let v = delta(self.origin, other.origin);
        let vertex = offset(self.origin, a, cross(v, b) / determinant);
        let sum = (a.0 + b.0, a.1 + b.1);
        let difference = delta(b, a);
        // Use a rotated large vector in the cancellation-prone cases.
        // The sign keeps the direction consistent with a-b or a+b.
        let direction = match (branch, dot(a, b) >= 0.) {
            (1, true) => {
                let u = left(sum);
                if determinant > 0. {
                    (-u.0, -u.1)
                } else {
                    u
                }
            }
            (1, false) => difference,
            (2, true) => sum,
            (2, false) => {
                let u = left(difference);
                if determinant > 0. {
                    u
                } else {
                    (-u.0, -u.1)
                }
            }
            _ => return None,
        };
        Some(through(vertex, unit(direction)?))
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
        // A known common endpoint needs no division by a possibly tiny
        // determinant. Opposite half-rays meet only there, even when
        // collinear. Same-side half-rays require a confidently nonzero
        // cross: otherwise their overlap is non-unique or unresolved.
        if self.extent.is_some() && other.extent.is_some() {
            for (p, a) in [(self.origin, self.end), (self.end, self.origin)] {
                for (q, b) in [(other.origin, other.end), (other.end, other.origin)] {
                    if p == q {
                        let u = delta(p, a);
                        let v = delta(q, b);
                        if determinant.abs() > EPS
                            || dot(unit(u)?, unit(v)?) < 0.
                            || confidently_noncollinear(u, v)
                        {
                            return Some(p);
                        }
                    }
                }
            }
        }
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
