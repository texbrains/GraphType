//! Editable single-contour paths. Verbs and point references are source data;
//! Bezier elements are evaluated geometry, independent of Qt and sampling.
use crate::Point;
use kurbo::{BezPath, PathEl};

pub const MAX_PATH_SEGMENTS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathVerb {
    Line,
    Quad,
    Cubic,
}
impl PathVerb {
    pub fn name(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Quad => "quad",
            Self::Cubic => "cubic",
        }
    }
    pub fn arity(self) -> usize {
        match self {
            Self::Line => 1,
            Self::Quad => 2,
            Self::Cubic => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathSpec {
    pub verbs: Vec<PathVerb>,
    pub closed: bool,
}
impl PathSpec {
    pub fn point_count(&self) -> usize {
        1 + self.verbs.iter().map(|v| v.arity()).sum::<usize>()
    }
    pub fn valid(&self) -> bool {
        !self.verbs.is_empty() && self.verbs.len() <= MAX_PATH_SEGMENTS
    }
    /// Canonical editable definition (point names, not sampled coordinates).
    pub fn source(&self, inputs: &[String]) -> String {
        let mut args = vec![inputs[0].clone()];
        let mut i = 1;
        for v in &self.verbs {
            let end = i + v.arity();
            args.push(format!("{}({})", v.name(), inputs[i..end].join(", ")));
            i = end;
        }
        if self.closed {
            args.push("close".into());
        }
        format!("path({})", args.join(", "))
    }
    /// Analytic control polygons remain independent of the display frame.
    pub fn build(&self, points: &[Point]) -> Option<BezPath> {
        if !self.valid()
            || points.len() != self.point_count()
            || !points.iter().all(|p| p.0.is_finite() && p.1.is_finite())
            || points.iter().all(|p| *p == points[0])
        {
            return None;
        }
        let mut path = BezPath::with_capacity(self.verbs.len() + 2);
        path.move_to(points[0]);
        let mut i = 1;
        for v in &self.verbs {
            match v {
                PathVerb::Line => path.line_to(points[i]),
                PathVerb::Quad => path.quad_to(points[i], points[i + 1]),
                PathVerb::Cubic => path.curve_to(points[i], points[i + 1], points[i + 2]),
            }
            i += v.arity();
        }
        if self.closed {
            path.close_path();
        }
        Some(path)
    }
}

/// Canonical page-space path protocol: the same bounded M/L/Q/C/Z opcodes
/// as native formula outlines, but one geometry path with stroke and fill.
pub(crate) fn serialize_elements<S: serde::Serializer>(
    elements: &[PathEl],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use serde::Serialize;
    let mut data = Vec::with_capacity(elements.len() * 7);
    for e in elements {
        match *e {
            PathEl::MoveTo(p) => data.extend([0., p.x, p.y]),
            PathEl::LineTo(p) => data.extend([1., p.x, p.y]),
            PathEl::QuadTo(a, b) => data.extend([2., a.x, a.y, b.x, b.y]),
            PathEl::CurveTo(a, b, c) => data.extend([3., a.x, a.y, b.x, b.y, c.x, c.y]),
            PathEl::ClosePath => data.push(4.),
        }
    }
    data.serialize(serializer)
}
