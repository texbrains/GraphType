//! Interior angle measurement and stable bisector direction.
use super::{cross, delta, dot, left, through, unit, Point, EPS};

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

    pub fn radians(&self) -> f64 {
        cross(self.a, self.b).abs().atan2(dot(self.a, self.b))
    }

    pub fn degrees(&self) -> f64 {
        self.radians().to_degrees()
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
