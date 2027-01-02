//! Declaration kinds and typed reference requirements.
use crate::messages as msg;

#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub name: String,
    pub kind: Kind,
    /// One-based source line, including blank lines and comments.
    pub line: usize,
}

/// A scalar projection of an evaluated geometric object, independent of
/// annotation formatting, style, visibility and publication scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryAccessor {
    Length,
    Radius,
    Area,
    AngleValue,
    XCoord,
    YCoord,
    UParam,
    VParam,
}

impl GeometryAccessor {
    pub(super) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "length" => Self::Length,
            "radius" => Self::Radius,
            "area" => Self::Area,
            "anglevalue" => Self::AngleValue,
            "xcoord" => Self::XCoord,
            "ycoord" => Self::YCoord,
            "uparam" => Self::UParam,
            "vparam" => Self::VParam,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::Radius => "radius",
            Self::Area => "area",
            Self::AngleValue => "anglevalue",
            Self::XCoord => "xcoord",
            Self::YCoord => "ycoord",
            Self::UParam => "uparam",
            Self::VParam => "vparam",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Area => "world2",
            Self::AngleValue => "rad",
            Self::UParam | Self::VParam => "parameter",
            _ => "world",
        }
    }

    fn accepts(self, target: &Kind) -> bool {
        target.numeric_queries().contains(&self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Point(f64, f64),
    ExpressionPoint {
        x_expression: crate::numeric::Expr,
        y_expression: crate::numeric::Expr,
        inputs: Vec<String>,
    },
    GeometryValue {
        accessor: GeometryAccessor,
        target: String,
    },
    NamedFunction {
        expression: crate::numeric::Expr,
        inputs: Vec<String>,
    },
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
    Conic {
        form: crate::plot::ConicForm,
        expressions: Vec<crate::numeric::Expr>,
        inputs: Vec<String>,
    },
    Implicit {
        expression: crate::numeric::Expr,
        inputs: Vec<String>,
    },
    CurveOperation {
        op: crate::CurveOp,
        parameters: Vec<crate::numeric::Expr>,
        inputs: Vec<String>,
    },
    CurveLabel {
        inputs: [String; 2],
    },
    Region {
        spec: crate::RegionSpec,
        inputs: Vec<String>,
    },
    Path {
        spec: crate::PathSpec,
        inputs: Vec<String>,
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
    Center(String),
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
            | Self::NamedFunction { inputs, .. }
            | Self::ExpressionPoint { inputs, .. }
            | Self::Function { inputs, .. }
            | Self::Parametric { inputs, .. }
            | Self::Polar { inputs, .. }
            | Self::Conic { inputs, .. }
            | Self::Implicit { inputs, .. }
            | Self::CurveOperation { inputs, .. }
            | Self::Path { inputs, .. }
            | Self::Region { inputs, .. } => inputs,
            Self::CurveLabel { inputs } => inputs,
            Self::Coordinates { origin, .. } => std::slice::from_ref(origin),
            Self::GeometryValue { target, .. } => std::slice::from_ref(target),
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
            | Self::Center(anchor)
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
            Self::Function { expression, .. } | Self::NamedFunction { expression, .. } => {
                format!("{name}(x)={}", expression.latex())
            }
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
            Self::Implicit { expression, .. } => format!(r"{name}:\quad {}=0", expression.latex()),
            Self::Conic {
                form, expressions, ..
            } => conic_latex(&name, *form, expressions),
            _ => return None,
        })
    }

    pub fn is_parameter_curve(&self) -> bool {
        matches!(
            self,
            Self::Function { .. }
                | Self::Parametric { .. }
                | Self::Polar { .. }
                | Self::Path { .. }
                | Self::Conic { .. }
                | Self::Circle(_)
                | Self::Incircle(_)
                | Self::Circumcircle(_)
                | Self::Line(_)
                | Self::Segment(_)
                | Self::Arrow(_)
                | Self::Parallel(_)
                | Self::Perpendicular(_)
                | Self::Bisector(_)
                | Self::LineBisector(..)
                | Self::Tangent(..)
                | Self::CurveOperation {
                    op: crate::CurveOp::Trim
                        | crate::CurveOp::Tangent
                        | crate::CurveOp::LevelTangent,
                    ..
                }
        )
    }
    pub fn is_region_boundary(&self) -> bool {
        matches!(
            self,
            Self::Region { .. }
                | Self::Triangle(_)
                | Self::Circle(_)
                | Self::Incircle(_)
                | Self::Circumcircle(_)
        ) || matches!(self,Self::Path{spec,..} if spec.closed)
    }
    pub fn is_point(&self) -> bool {
        matches!(
            self,
            Self::Point(..)
                | Self::ExpressionPoint { .. }
                | Self::Midpoint(_)
                | Self::Center(_)
                | Self::Intersect(..)
                | Self::Common(_)
                | Self::Foot(_)
                | Self::CurveOperation {
                    op: crate::CurveOp::Point
                        | crate::CurveOp::Intersection
                        | crate::CurveOp::LevelIntersection,
                    ..
                }
        )
    }

    /// The getter tokens supported by this declaration's geometric type,
    /// regardless of its current defined/undefined state.
    pub fn numeric_queries(&self) -> &'static [&'static str] {
        match self {
            Self::Segment(_) | Self::Arrow(_) => &["length"],
            Self::Circle(_) | Self::Incircle(_) | Self::Circumcircle(_) => &["radius"],
            Self::Triangle(_) => &["area"],
            Self::Angle(_) | Self::RightAngle(_) => &["anglevalue"],
            Self::CurveOperation {
                op: crate::CurveOp::Intersection,
                ..
            } => &["xcoord", "ycoord", "uparam", "vparam"],
            Self::CurveOperation {
                op: crate::CurveOp::LevelIntersection,
                ..
            } => &["xcoord", "ycoord", "uparam"],
            _ if self.is_point() => &["xcoord", "ycoord"],
            _ => &[],
        }
    }

    pub fn is_scalar(&self) -> bool {
        matches!(
            self,
            Self::Scalar { .. } | Self::Slider { .. } | Self::GeometryValue { .. }
        )
    }

    /// Whether this lexical input slot is a call rather than a bare scalar.
    /// Coordinate-system inputs have index zero and are not call references.
    pub fn reference_is_function(&self, index: usize) -> bool {
        let pair = |x: &crate::numeric::Expr, y: &crate::numeric::Expr, local, index| {
            if x.call_references().is_empty() && y.call_references().is_empty() {
                return false;
            }
            x.references(local)
                .chain(y.references(local))
                .nth(index)
                .is_some_and(|(_, _, call)| call)
        };
        let one = |expression: &crate::numeric::Expr, local, index| {
            !expression.call_references().is_empty()
                && expression
                    .references(local)
                    .nth(index)
                    .is_some_and(|(_, _, call)| call)
        };
        match self {
            Self::CurveOperation { op, parameters, .. } if index >= op.operands() => parameters
                .iter()
                .flat_map(|e| e.references(None))
                .nth(index - op.operands())
                .is_some_and(|(_, _, call)| call),
            Self::Scalar { expression, .. } => one(expression, None, index),
            Self::ExpressionPoint {
                x_expression,
                y_expression,
                ..
            } => pair(x_expression, y_expression, None, index),
            Self::Function { expression, .. } if index > 0 => one(expression, Some("x"), index - 1),
            Self::Polar { expression, .. } if index > 0 => {
                one(expression, Some("theta"), index - 1)
            }
            Self::Parametric {
                x_expression,
                y_expression,
                ..
            } if index > 0 => pair(x_expression, y_expression, Some("t"), index - 1),
            Self::Conic { expressions, .. } if index > 0 => expressions
                .iter()
                .flat_map(|e| e.references(None))
                .nth(index - 1)
                .is_some_and(|(_, _, call)| call),
            Self::Implicit { expression, .. }
            | Self::Region {
                spec: crate::RegionSpec::Inequality { expression, .. },
                ..
            } if index > 0 => expression
                .plane_references()
                .nth(index - 1)
                .is_some_and(|(_, _, call)| call),
            _ => false,
        }
    }

    pub(super) fn numeric_expressions(&self) -> [Option<&crate::numeric::Expr>; 6] {
        match self {
            Self::CurveOperation { parameters, .. } => std::array::from_fn(|i| parameters.get(i)),
            Self::Scalar { expression, .. }
            | Self::NamedFunction { expression, .. }
            | Self::Function { expression, .. }
            | Self::Polar { expression, .. } => [Some(expression), None, None, None, None, None],
            Self::ExpressionPoint {
                x_expression,
                y_expression,
                ..
            }
            | Self::Parametric {
                x_expression,
                y_expression,
                ..
            } => [
                Some(x_expression),
                Some(y_expression),
                None,
                None,
                None,
                None,
            ],
            Self::Conic { expressions, .. } => std::array::from_fn(|i| expressions.get(i)),
            Self::Implicit { expression, .. }
            | Self::Region {
                spec: crate::RegionSpec::Inequality { expression, .. },
                ..
            } => [Some(expression), None, None, None, None, None],
            _ => [None; 6],
        }
    }

    pub(super) fn check_input(
        &self,
        index: usize,
        name: &str,
        target: &Self,
    ) -> Result<(), String> {
        if self.reference_is_function(index) {
            return if matches!(target, Self::NamedFunction { .. }) {
                Ok(())
            } else {
                Err(msg::not_named_function(name))
            };
        }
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
                    | Self::CurveOperation {
                        op: crate::CurveOp::Tangent | crate::CurveOp::LevelTangent,
                        ..
                    }
            );
        let circle = matches!(
            target,
            Self::Circle(_) | Self::Incircle(_) | Self::Circumcircle(_)
        );
        match (self, index) {
            (Self::CurveOperation { op, .. }, i) if i >= op.operands() => {
                if !target.is_scalar() {
                    return Err(msg::not_scalar(name));
                }
            }
            (
                Self::CurveOperation {
                    op: crate::CurveOp::Locus,
                    ..
                },
                0,
            ) => {
                if !target.is_point() {
                    return Err(msg::not_point(name));
                }
            }
            (
                Self::CurveOperation {
                    op: crate::CurveOp::Locus,
                    ..
                },
                1,
            ) => {
                if !matches!(target, Self::Slider { .. }) {
                    return Err(msg::curve_slider(name));
                }
            }
            (
                Self::CurveOperation {
                    op: crate::CurveOp::LevelTangent,
                    ..
                },
                0,
            ) => {
                if !target.is_point() {
                    return Err(msg::not_point(name));
                }
            }
            (
                Self::CurveOperation {
                    op: crate::CurveOp::LevelIntersection | crate::CurveOp::LevelTangent,
                    ..
                },
                1,
            ) => {
                if !matches!(target, Self::Implicit { .. } | Self::Conic { .. }) {
                    return Err(msg::not_function_curve(name));
                }
            }
            (Self::CurveOperation { .. }, _) => {
                if !target.is_parameter_curve() {
                    return Err(msg::curve_parameter_target(name));
                }
            }
            (
                Self::Region {
                    spec: crate::RegionSpec::Inequality { .. },
                    ..
                },
                0,
            ) => {
                if !matches!(target, Self::Coordinates { .. }) {
                    return Err(msg::not_coordinate_system(name));
                }
            }
            (
                Self::Region {
                    spec: crate::RegionSpec::Inequality { .. },
                    ..
                },
                1..,
            ) => {
                if !target.is_scalar() {
                    return Err(msg::not_scalar(name));
                }
            }
            (
                Self::Region {
                    spec: crate::RegionSpec::Boolean(_),
                    ..
                },
                _,
            ) => {
                if !target.is_region_boundary() {
                    return Err(msg::not_region_boundary(name));
                }
            }
            (Self::Legend { .. }, 1..) => {} // Swatches reference appearance, not geometry.
            (Self::Coordinates { .. }, _) => {
                if !matches!(target, Self::Point(..)) {
                    return Err(msg::not_free(name));
                }
            }
            (
                Self::Function { .. }
                | Self::Parametric { .. }
                | Self::Polar { .. }
                | Self::Conic { .. }
                | Self::Implicit { .. },
                0,
            ) => {
                if !matches!(target, Self::Coordinates { .. }) {
                    return Err(msg::not_coordinate_system(name));
                }
            }
            (
                Self::Scalar { .. } | Self::NamedFunction { .. } | Self::ExpressionPoint { .. },
                _,
            )
            | (
                Self::Function { .. }
                | Self::Parametric { .. }
                | Self::Polar { .. }
                | Self::Conic { .. }
                | Self::Implicit { .. },
                1..,
            ) => {
                if !target.is_scalar() {
                    return Err(msg::not_scalar(name));
                }
            }
            (Self::GeometryValue { accessor, .. }, _) => {
                if !accessor.accepts(target) {
                    return Err(msg::geometry_value_target(accessor.as_str(), name));
                }
            }
            (Self::CurveLabel { .. }, 1) => {
                if !matches!(
                    target,
                    Self::Function { .. }
                        | Self::Parametric { .. }
                        | Self::Polar { .. }
                        | Self::Conic { .. }
                        | Self::Implicit { .. }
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
            (Self::Tangent(..), 1) | (Self::Center(_), _) => {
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

fn conic_latex(
    name: &str,
    form: crate::plot::ConicForm,
    expressions: &[crate::numeric::Expr],
) -> String {
    use crate::plot::ConicForm::*;
    let e: Vec<_> = expressions.iter().map(|e| e.latex()).collect();
    if form == General {
        let monomials = ["x^2", "xy", "y^2", "x", "y", ""];
        let mut terms = Vec::new();
        for (expr, m) in expressions.iter().zip(monomials) {
            let n = expr.source().trim().parse::<f64>().ok();
            if n == Some(0.) {
                continue;
            }
            let coefficient = expr.latex();
            let term = match n {
                Some(v) if v.abs() == 1. && !m.is_empty() => {
                    format!("{}{m}", if v < 0. { "-" } else { "" })
                }
                Some(_) => format!("{coefficient}{m}"),
                None if m.is_empty() => format!(r"\left({coefficient}\right)"),
                None => format!(r"\left({coefficient}\right){m}"),
            };
            terms.push(term);
        }
        let mut result = String::new();
        for term in terms {
            if !result.is_empty() && !term.starts_with('-') {
                result.push('+');
            }
            result.push_str(&term);
        }
        if result.is_empty() {
            result.push('0');
        }
        return format!(r"{name}:\quad {result}=0");
    }
    let theta = if form == Parabola { &e[3] } else { &e[4] };
    let x = format!(r"\left(x-\left({}\right)\right)", e[0]);
    let y = format!(r"\left(y-\left({}\right)\right)", e[1]);
    let (u, v) = if expressions[if form == Parabola { 3 } else { 4 }]
        .source()
        .trim()
        .parse::<f64>()
        == Ok(0.)
    {
        (x, y)
    } else {
        (
            format!(r"\left({x}\cos\left({theta}\right)+{y}\sin\left({theta}\right)\right)"),
            format!(r"\left(-{x}\sin\left({theta}\right)+{y}\cos\left({theta}\right)\right)"),
        )
    };
    match form {
        Ellipse | Hyperbola => format!(
            r"{name}:\quad \frac{{{u}^2}}{{\left({}\right)^2}}{}\frac{{{v}^2}}{{\left({}\right)^2}}=1",
            e[2],
            if form == Ellipse { "+" } else { "-" },
            e[3]
        ),
        Parabola => format!(r"{name}:\quad {v}^2=4\left({}\right){u}", e[2]),
        General => unreachable!(),
    }
}
