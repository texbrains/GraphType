//! The world-space center and scale of the drawing on its page.
use crate::{messages as msg, Circle, Kind, Point, Scene, Shape};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub center: Point,
    pub scale: f64,
}

impl Frame {
    pub(crate) fn validate(self) -> Result<(), String> {
        let (x, y) = self.center;
        if !x.is_finite() || !y.is_finite() || !self.scale.is_finite() || self.scale <= 0.0 {
            return Err(msg::invalid_frame().into());
        }
        Ok(())
    }

    pub fn project(self, (x, y): Point) -> Point {
        (
            450.0 + (x - self.center.0) * self.scale,
            320.0 - (y - self.center.1) * self.scale,
        )
    }

    /// Fit the finite construction, letting outsized circumcircles run past the page.
    pub(crate) fn fit(scene: &Scene) -> Self {
        let mut points = scene
            .decls
            .iter()
            .flat_map(|d| match scene.shape(&d.name) {
                Some(Shape::Point(p)) => [Some(p), None],
                Some(Shape::Coordinates(cs)) => cs.corners().map(Some),
                _ => [None, None],
            })
            .flatten();
        let Some((x, y)) = points.next() else {
            return Self {
                center: (0., 0.),
                scale: 100.,
            };
        };
        let (mut left, mut right, mut bottom, mut top) = (x, x, y, y);
        for (x, y) in points {
            left = left.min(x);
            right = right.max(x);
            bottom = bottom.min(y);
            top = top.max(y);
        }
        let span = (right - left).max(top - bottom);
        if span == 0.0 {
            return Self {
                center: (x, y),
                scale: 100.,
            };
        }
        for d in &scene.decls {
            let Some(Shape::Circle(Circle {
                center: (x, y),
                radius: r,
            })) = scene.shape(&d.name)
            else {
                continue;
            };
            if matches!(d.kind, Kind::Circle(_)) || r <= span {
                left = left.min(x - r);
                right = right.max(x + r);
                bottom = bottom.min(y - r);
                top = top.max(y + r);
            }
        }
        // Preserve the existing fit arithmetic and validation contract. In
        // particular, a subnormal world extent requiring an infinite scale
        // must fail validation, not be silently clamped to a different scale.
        let center = ((left + right) / 2., (bottom + top) / 2.);
        let scale = (756.0 / (right - left)).min(496.0 / (top - bottom));
        Self { center, scale }
    }
}
