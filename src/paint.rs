//! Page-space primitives. Both the desktop and the SVG writer use these coordinates and styles.
use crate::Point;
use std::fmt::Write;

#[derive(serde::Serialize)]
#[serde(untagged)]
pub(crate) enum Paint {
    Circle {
        circle: [f64; 3],
        stroke: String,
        width: f64,
        fill: String,
    },
    Segment {
        line: [f64; 4],
        stroke: String,
        width: f64,
    },
    Arrow {
        arrow: [f64; 8],
        stroke: String,
        width: f64,
    },
    Triangle {
        triangle: [f64; 6],
        stroke: String,
        width: f64,
    },
    Label(String),
}

impl Paint {
    pub(crate) fn write_svg(&self, svg: &mut String, (x, y): Point) {
        match self {
            Self::Circle { circle: [cx, cy, r], stroke, width, fill } => write!(
                svg,
                r#"<circle cx="{cx:.4}" cy="{cy:.4}" r="{r:.4}" fill="{fill}" stroke="{stroke}" stroke-width="{width}"/>"#
            ),
            Self::Segment { line: [a, b, c, d], stroke, width } => write!(
                svg,
                r#"<line x1="{a:.4}" y1="{b:.4}" x2="{c:.4}" y2="{d:.4}" stroke="{stroke}" stroke-width="{width}"/>"#
            ),
            Self::Arrow { arrow: [a, b, c, d, e, f, g, h], stroke, width } => write!(
                svg,
                r#"<line x1="{a:.4}" y1="{b:.4}" x2="{c:.4}" y2="{d:.4}" stroke="{stroke}" stroke-width="{width}"/><polygon points="{c:.4},{d:.4} {e:.4},{f:.4} {g:.4},{h:.4}" fill="{stroke}"/>"#
            ),
            Self::Triangle { triangle: [a, b, c, d, e, f], stroke, width } => write!(
                svg,
                r#"<polygon points="{a:.4},{b:.4} {c:.4},{d:.4} {e:.4},{f:.4}" fill="none" stroke="{stroke}" stroke-linejoin="round" stroke-width="{width}"/>"#
            ),
            Self::Label(outline) => write!(
                svg,
                r#"<g transform="translate({x:.4} {y:.4})">{outline}</g>"#
            ),
        }
        .expect("write to string");
    }
}
