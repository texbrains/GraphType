//! Stable retained geometry, input handles and immutable ink identity.
use super::Placement;
use crate::{
    messages as msg,
    paint::Paint,
    placement::{Bounds, Obstacle},
    Frame, Kind, Point, Shape, Style,
};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Handle {
    pub name: String,
    pub free: bool,
    pub x: f64,
    pub y: f64,
    pub px: f64,
    pub py: f64,
}

impl Handle {
    pub(super) fn project(
        decl: &crate::Declaration,
        frame: Frame,
        (x, y): Point,
    ) -> Result<Self, String> {
        let (px, py) = frame.project((x, y));
        if !px.is_finite() || !py.is_finite() {
            return Err(msg::point_projection(&decl.name));
        }
        Ok(Self {
            name: decl.name.clone(),
            free: matches!(decl.kind, Kind::Point(..)),
            x,
            y,
            px,
            py,
        })
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct HiddenPoint {
    pub id: u32,
    pub locked: bool,
    #[serde(flatten)]
    pub point: Handle,
}

#[derive(Clone)]
pub struct Graphic {
    pub kind: &'static str,
    pub id: u32,
    pub locked: bool,
    pub order: usize,
    pub layer: u8,
    pub bounds: Bounds,
    pub offset: Point,
    pub(super) placement: Option<Placement>,
    pub(super) ink: Arc<Ink>,
}

// The label outline survives position changes. The placement is frame-specific.
pub(super) struct Ink {
    pub(super) name: String,
    pub(super) color: String,
    pub(super) style: Style,
    pub(super) body: Paint,
    pub(super) kind: InkKind,
}

pub(super) enum InkKind {
    Chart,
    Mark {
        shape: Shape,
        end_insets: [f64; 2],
        point: Option<Handle>,
        obstacles: Vec<Obstacle>,
    },
    Label {
        radius: f64,
        baseline: Point,
        size: Point,
    },
}

impl Graphic {
    pub fn name(&self) -> &str {
        &self.ink.name
    }

    pub fn opacity(&self) -> f64 {
        self.ink.style.opacity.unwrap_or(1.)
    }

    pub fn fill_opacity(&self) -> f64 {
        self.ink.style.fill_opacity.unwrap_or(1.)
    }

    pub fn stroke_opacity(&self) -> f64 {
        self.ink.style.stroke_opacity.unwrap_or(1.)
    }

    pub(crate) fn visible_ink(&self) -> bool {
        if self.opacity() == 0. {
            return false;
        }
        if self.layer == 3 || self.stroke_opacity() > 0. {
            return true;
        }
        self.fill_opacity() > 0.
            && matches!(&self.ink.body, Paint::Circle {fill, ..} | Paint::Triangle {fill, ..} | Paint::Path {fill, ..} if fill != "none")
    }

    pub fn dash_pattern(&self) -> Option<Vec<f64>> {
        self.ink
            .style
            .dash
            .map(|dash| dash.pattern(self.ink.body.width()))
            .filter(|p| !p.is_empty())
    }

    // The search can cover a larger area than the painted ink.
    pub fn paint_bounds(&self) -> Bounds {
        if let InkKind::Label {
            size: (w, h),
            baseline: (x, y),
            ..
        } = self.ink.kind
        {
            let center = (self.offset.0 - x, self.offset.1 - y);
            [
                center.0 - w / 2.,
                center.1 - h / 2.,
                center.0 + w / 2.,
                center.1 + h / 2.,
            ]
        } else {
            self.bounds
        }
    }

    pub fn body(&self) -> &impl serde::Serialize {
        &self.ink.body
    }

    pub fn point(&self) -> Option<&Handle> {
        match &self.ink.kind {
            InkKind::Mark { point, .. } => point.as_ref(),
            InkKind::Label { .. } | InkKind::Chart => None,
        }
    }

    /// This mark is an unbounded mathematical line, not a segment.
    pub fn is_infinite_line(&self) -> bool {
        matches!(
            self.ink.kind,
            InkKind::Mark {
                shape: Shape::Line(_),
                ..
            }
        )
    }

    pub(super) fn invalidation_bounds(&self, unbounded: bool) -> Bounds {
        if unbounded && self.is_infinite_line() {
            [
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::INFINITY,
            ]
        } else {
            self.bounds
        }
    }

    pub fn same_ink(&self, old: &Self) -> bool {
        Arc::ptr_eq(&self.ink, &old.ink)
    }

    pub fn label(&self) -> Option<(&str, Point)> {
        self.placement.map(|p| (self.ink.name.as_str(), p.anchor))
    }

    pub fn unchanged(&self, old: &Self) -> bool {
        self.same_ink(old)
            && self.order == old.order
            && self.locked == old.locked
            && self.offset == old.offset
            && self.label() == old.label()
    }
}
