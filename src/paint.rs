//! Page-space primitives. Both the desktop and the SVG writer use these coordinates and styles.
use crate::labels::Label;
use crate::{Point, Style};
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
        #[serde(skip_serializing_if = "Option::is_none")]
        tail: Option<[f64; 4]>,
        open: bool,
        stroke: String,
        width: f64,
    },
    Triangle {
        triangle: [f64; 6],
        fill: String,
        stroke: String,
        width: f64,
    },
    Mark {
        strokes: Vec<Vec<Point>>,
        stroke: String,
        width: f64,
    },
    Path {
        #[serde(serialize_with = "crate::geometry::serialize_elements")]
        path: Vec<kurbo::PathEl>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        region: bool,
        stroke: String,
        width: f64,
        fill: String,
    },
    Label(Label),
}

impl Paint {
    // Arrowhead polygons are stroke ink, not a separate interior fill.
    pub(crate) fn component_alpha(&self, style: &Style) -> (f64, f64) {
        let stroke = style.stroke_opacity.unwrap_or(1.);
        let fill = if matches!(self, Self::Arrow { .. }) {
            stroke
        } else {
            style.fill_opacity.unwrap_or(1.)
        };
        (fill, stroke)
    }

    pub(crate) fn width(&self) -> f64 {
        match self {
            Self::Circle { width, .. }
            | Self::Segment { width, .. }
            | Self::Arrow { width, .. }
            | Self::Triangle { width, .. }
            | Self::Mark { width, .. }
            | Self::Path { width, .. } => *width,
            Self::Label(_) => unreachable!("text has no stroke"),
        }
    }

    pub(crate) fn write_shape(&self, svg: &mut String, style: &Style) {
        let dash = style
            .dash
            .map(|d| d.pattern(self.width()))
            .filter(|p| !p.is_empty())
            .map_or_else(String::new, |pattern| {
                let lengths = pattern
                    .iter()
                    .map(f64::to_string)
                    .collect::<Vec<_>>()
                    .join(" ");
                format!(r#" stroke-dasharray="{lengths}""#)
            });
        match self {
            Self::Circle {
                circle: [cx, cy, r],
                stroke,
                width,
                fill,
            } => {
                write!(
                    svg,
                    r#"<circle cx="{cx:.4}" cy="{cy:.4}" r="{r:.4}" fill="{fill}" stroke="{stroke}" stroke-width="{width}"{dash}/>"#
                ).unwrap();
            }
            Self::Segment {
                line: [a, b, c, d],
                stroke,
                width,
            }
            | Self::Arrow {
                arrow: [a, b, c, d, ..],
                stroke,
                width,
                ..
            } => {
                write!(
                    svg,
                    r#"<line x1="{a:.4}" y1="{b:.4}" x2="{c:.4}" y2="{d:.4}" stroke="{stroke}" stroke-width="{width}"{dash}/>"#
                ).unwrap();
                if let Self::Arrow {
                    arrow: [_, _, _, _, e, f, g, h],
                    tail,
                    open,
                    ..
                } = self
                {
                    if *open {
                        write!(
                            svg,
                            r#"<polyline points="{e:.4},{f:.4} {c:.4},{d:.4} {g:.4},{h:.4}" fill="none" stroke="{stroke}" stroke-width="{width}" stroke-linejoin="round"/>"#
                        ).unwrap();
                    } else {
                        write!(
                            svg,
                            r#"<polygon points="{c:.4},{d:.4} {e:.4},{f:.4} {g:.4},{h:.4}" fill="{stroke}"/>"#
                        ).unwrap();
                    }
                    if let Some([i, j, k, l]) = tail {
                        write!(
                            svg,
                            r#"<polygon points="{a:.4},{b:.4} {i:.4},{j:.4} {k:.4},{l:.4}" fill="{stroke}"/>"#
                        ).unwrap();
                    }
                }
            }
            Self::Triangle {
                triangle: [a, b, c, d, e, f],
                stroke,
                width,
                fill,
            } => {
                write!(
                    svg,
                    r#"<polygon points="{a:.4},{b:.4} {c:.4},{d:.4} {e:.4},{f:.4}" fill="{fill}" stroke="{stroke}" stroke-linejoin="round" stroke-width="{width}"{dash}/>"#
                ).unwrap();
            }
            Self::Mark {
                strokes,
                stroke,
                width,
            } => {
                for path in strokes {
                    svg.push_str(r#"<polyline points=""#);
                    for (x, y) in path {
                        write!(svg, "{x:.4},{y:.4} ").unwrap();
                    }
                    write!(
                        svg,
                        r#"" fill="none" stroke="{stroke}" stroke-width="{width}" stroke-linejoin="round"{dash}/>"#
                    ).unwrap();
                }
            }
            Self::Path {
                path,
                stroke,
                width,
                fill,
                ..
            } => {
                use kurbo::PathEl::*;
                svg.push_str(r#"<path d=""#);
                for &element in path {
                    match element {
                        MoveTo(p) => write!(svg, "M{:.4},{:.4} ", p.x, p.y).unwrap(),
                        LineTo(p) => write!(svg, "L{:.4},{:.4} ", p.x, p.y).unwrap(),
                        QuadTo(a, b) => {
                            write!(svg, "Q{:.4},{:.4} {:.4},{:.4} ", a.x, a.y, b.x, b.y).unwrap()
                        }
                        CurveTo(a, b, c) => write!(
                            svg,
                            "C{:.4},{:.4} {:.4},{:.4} {:.4},{:.4} ",
                            a.x, a.y, b.x, b.y, c.x, c.y
                        )
                        .unwrap(),
                        ClosePath => svg.push_str("Z "),
                    }
                }
                write!(svg,r#"" fill="{fill}" fill-rule="nonzero" stroke="{stroke}" stroke-width="{width}" stroke-linejoin="round"{dash}/>"#).unwrap();
            }
            Self::Label(_) => unreachable!("labels use the text export mode"),
        }
    }
}
