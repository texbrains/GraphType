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

/// A native single-page printed PDF. Dimensions and margins use 96 CSS
/// pixels per inch, not viewport or printer device pixels. The cropped
/// drawing is centered in the printable rectangle at one uniform scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfPage {
    pub(crate) sheet: Sheet,
    pub(crate) size: [f64; 2],
    pub(crate) origin: [f64; 2],
}

impl PdfPage {
    /// Size is [width, height]; margins are [left, top, right, bottom].
    /// Omitting the requested width fits the drawing to the printable area.
    pub fn new(
        bounds: [f64; 4],
        width: Option<f64>,
        size: [f64; 2],
        margins: [f64; 4],
    ) -> Result<Self, String> {
        let [l, t, r, b] = margins;
        let [w, h] = size;
        let printable_w = w - l - r;
        let printable_h = h - t - b;
        let span = bounds[2] - bounds[0];
        let rise = bounds[3] - bounds[1];
        if !size.iter().all(|v| (0.25..=1_000_000.).contains(v))
            || !margins.iter().all(|v| v.is_finite() && *v >= 0.)
            || printable_w <= 0.
            || printable_h <= 0.
            || !span.is_finite()
            || !rise.is_finite()
            || span <= 0.
            || rise <= 0.
        {
            return Err(msg::export_region().into());
        }
        let maximum_width = printable_w.min(printable_h * (span / rise));
        let sheet = Sheet::new(bounds, Some(width.unwrap_or(maximum_width)))?;
        // Only accommodate floating-point rounding at a mathematically
        // exact fit, never scale down the user's requested physical width.
        let tolerance = 1e-8;
        if sheet.width > printable_w + tolerance || sheet.height > printable_h + tolerance {
            return Err(msg::export_region().into());
        }
        Ok(Self {
            sheet,
            size,
            origin: [
                l + (printable_w - sheet.width).max(0.) / 2.,
                t + (printable_h - sheet.height).max(0.) / 2.,
            ],
        })
    }

    pub fn scale(self) -> f64 {
        self.sheet.scale
    }
}
