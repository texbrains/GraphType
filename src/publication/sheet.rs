//! Validated finite output dimensions and uniform physical projection.
use crate::{messages as msg, Point};

/// A finite publication region in the editor's canonical projected coordinates.
/// Its physical size is independent of the workspace, with uniform scaling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sheet {
    pub bounds: [f64; 4],
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            bounds: [0., 0., 900., 640.],
            width: 900.,
            height: 640.,
            scale: 1.,
        }
    }
}

impl Sheet {
    pub(crate) fn new(bounds: [f64; 4], width: Option<f64>) -> Result<Self, String> {
        let [l, t, r, b] = bounds;
        let span = r - l;
        let rise = b - t;
        let width = width.unwrap_or(span);
        let scale = width / span;
        let height = rise * scale;
        // Keep the finite output size valid in all coordinate backends, and
        // reject degenerate regions before they reach any vector writer.
        if !bounds.iter().all(|v| v.is_finite())
            || !span.is_finite()
            || !rise.is_finite()
            || span <= 0.
            || rise <= 0.
            || !(0.25..=1_000_000.).contains(&width)
            || !(0.25..=1_000_000.).contains(&height)
            || !scale.is_finite()
            || scale <= 0.
        {
            return Err(msg::export_region().into());
        }
        Ok(Self {
            bounds,
            width,
            height,
            scale,
        })
    }

    pub(crate) fn project(self, (x, y): Point) -> Point {
        (
            (x - self.bounds[0]) * self.scale,
            (y - self.bounds[1]) * self.scale,
        )
    }
}
