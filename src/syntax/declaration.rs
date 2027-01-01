//! Declaration kinds and typed reference requirements.
use crate::messages as msg;

#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub name: String,
    pub kind: Kind,
    /// One-based source line, including blank lines and comments.
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Point(f64, f64),
    Scalar {
        expression: crate::numeric::Expr,
        inputs: Vec<String>,
    },
    Slider {
        value: f64,
        range: [f64; 2],
        step: f64,
    },
    Coordinates {
        origin: String,
        x_range: [f64; 2],
        y_range: [f64; 2],
        scale: [f64; 2],
    },
    Function {
        expression: crate::numeric::Expr,
        inputs: Vec<String>,
        domain: [f64; 2],
    },
    Parametric {
        x_expression: crate::numeric::Expr,
        y_expression: crate::numeric::Expr,
        inputs: Vec<String>,
        domain: [f64; 2],
    },
    Polar {
        expression: crate::numeric::Expr,
        inputs: Vec<String>,
        domain: [f64; 2],
    },
    CurveLabel {
        inputs: [String; 2],
    },
    Segment([String; 2]),
    Axis {
        ends: [String; 2],
        range: [f64; 2],
        title: crate::text::Block,
    },
    Legend {
        inputs: Vec<String>,
        rows: Vec<crate::text::Block>,
    },
    Arrow([String; 2]),
    Measure(String),
    Formula {
        anchor: String,
        latex: String,
    },
    Text {
        anchor: String,
        block: crate::text::Block,
    },
    Midpoint([String; 2]),
    Circle([String; 2]),
    Line([String; 2]),
    Intersect([String; 2], u8),
    Common([String; 3]),
    Foot([String; 2]),
    Parallel([String; 2]),
    Perpendicular([String; 2]),
    Bisector([String; 3]),
    LineBisector([String; 2], u8),
    Tangent([String; 2], u8),
    Angle([String; 3]),
    RightAngle([String; 3]),
    Ticks(String, u8),
    ParallelMark(String, u8),
    Triangle([String; 3]),
    Incircle([String; 3]),
    Circumcircle([String; 3]),
}

impl Kind {
    pub fn references(&self) -> &[String] {
        match self {
            Self::Point(..) | Self::Slider { .. } => &[],
            Self::Axis { ends, .. } => ends,
            Self::Legend { inputs, .. }
            | Self::Scalar { inputs, .. }
            | Self::Function { inputs, .. }
            | Self::Parametric { inputs, .. }
            | Self::Polar { inputs, .. } => inputs,
            Self::CurveLabel { inputs } => inputs,
            Self::Coordinates { origin, .. } => std::slice::from_ref(origin),
            Self::Segment(p)
            | Self::Arrow(p)
            | Self::Midpoint(p)
            | Self::Circle(p)
            | Self::Line(p)
            | Self::LineBisector(p, _)
            | Self::Intersect(p, _)
            | Self::Foot(p)
            | Self::Parallel(p)
            | Self::Perpendicular(p)
            | Self::Tangent(p, _) => p,
            Self::Measure(anchor)
            | Self::Formula { anchor, .. }
            | Self::Text { anchor, .. }
            | Self::Ticks(anchor, _)
            | Self::ParallelMark(anchor, _) => std::slice::from_ref(anchor),
            Self::Common(p)
            | Self::Triangle(p)
            | Self::Incircle(p)
            | Self::Circumcircle(p)
            | Self::Bisector(p)
            | Self::Angle(p)
            | Self::RightAngle(p) => p,
        }
    }

    /// Shared generated equation for curve labels and inspector metadata.
    pub fn curve_latex(&self, name: &str) -> Option<String> {
        let name = crate::numeric::latex_identifier(name);
        Some(match self {
            Self::Function { expression, .. } => format!("{name}(x)={}", expression.latex()),
            Self::Parametric {
                x_expression,
                y_expression,
                ..
            } => format!(
                r"{name}:\quad x(t)={},\quad y(t)={}",
                x_expression.latex(),
                y_expression.latex()
            ),
            Self::Polar { expression, .. } => {
                format!(r"{name}:\quad r(\theta)={}", expression.latex())
            }
            _ => return None,
        })
    }

    pub fn is_point(&self) -> bool {
        matches!(
            self,
            Self::Point(..)
                | Self::Midpoint(_)
                | Self::Intersect(..)
                | Self::Common(_)
                | Self::Foot(_)
        )
    }

    pub(super) fn check_input(
        &self,
        index: usize,
        name: &str,
        target: &Self,
    ) -> Result<(), String> {
        let finite = matches!(target, Self::Segment(_) | Self::Arrow(_));
        let linear = finite
            || matches!(
                target,
                Self::Line(_)
                    | Self::Parallel(_)
                    | Self::Perpendicular(_)
                    | Self::Bisector(_)
                    | Self::LineBisector(..)
                    | Self::Tangent(..)
            );
        let circle = matches!(
            target,
            Self::Circle(_) | Self::Incircle(_) | Self::Circumcircle(_)
        );
        match (self, index) {
            (Self::Legend { .. }, 1..) => {} // Swatches reference appearance, not geometry.
            (Self::Coordinates { .. }, _) => {
                if !matches!(target, Self::Point(..)) {
                    return Err(msg::not_free(name));
                }
            }
            (Self::Function { .. } | Self::Parametric { .. } | Self::Polar { .. }, 0) => {
                if !matches!(target, Self::Coordinates { .. }) {
                    return Err(msg::not_coordinate_system(name));
                }
            }
            (Self::Scalar { .. }, _)
            | (Self::Function { .. } | Self::Parametric { .. } | Self::Polar { .. }, 1..) => {
                if !matches!(target, Self::Scalar { .. } | Self::Slider { .. }) {
                    return Err(msg::not_scalar(name));
                }
            }
            (Self::CurveLabel { .. }, 1) => {
                if !matches!(
                    target,
                    Self::Function { .. } | Self::Parametric { .. } | Self::Polar { .. }
                ) {
                    return Err(msg::not_function_curve(name));
                }
            }
            (Self::Measure(_), _) => {
                if target.quantity().is_none() {
                    return Err(msg::not_measurable(name));
                }
            }
            (Self::Text { .. } | Self::Formula { .. }, _) => {
                if !target.is_point() && !finite {
                    return Err(msg::invalid_anchor(name));
                }
            }
            (Self::Ticks(..) | Self::ParallelMark(..), _) => {
                if !finite {
                    return Err(msg::not_segment(name));
                }
            }
            (Self::Foot(_) | Self::Parallel(_) | Self::Perpendicular(_), 1)
            | (Self::LineBisector(..), _) => {
                if !linear {
                    return Err(msg::not_linear(name));
                }
            }
            (Self::Intersect(..) | Self::Common(_), _) => {
                if !linear && !circle {
                    return Err(msg::not_curve(name));
                }
            }
            (Self::Tangent(..), 1) => {
                if !circle {
                    return Err(msg::not_circle(name));
                }
            }
            _ if !target.is_point() => return Err(msg::not_point(name)),
            _ => {}
        }
        Ok(())
    }
}
