//! Validated mathematical coordinate frame and world mapping.
use crate::Point;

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
