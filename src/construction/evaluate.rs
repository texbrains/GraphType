//! Declaration evaluation and stable diagnostic categories; no display or projection.
use super::{Construction, Shape};
use crate::geometry::{circles, Angle};
use crate::{messages as msg, numeric::BoundFunction, Circle, Kind, Point};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Default, PartialEq)]
pub(super) struct ResultShape {
    pub(super) shape: Option<Shape>,
    pub(super) warning: Option<Warning>,
    pub(super) bound: Option<Arc<BoundFunction>>,
    pub(super) path: Option<Arc<kurbo::BezPath>>,
    pub(super) region: Option<Arc<crate::RegionGeometry>>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Warning {
    Unstable,
    Coincident,
    NoIntersection,
    NoTangent,
    Degenerate,
    NotRight,
    CoordinateRange,
    ExpressionPointRange,
    GeometryValueUndefined,
    ConicParameters,
    PathDegenerate,
    Region(crate::RegionError),
    Numeric(&'static str),
}

impl Warning {
    pub(super) fn code(self) -> &'static str {
        match self {
            Self::Unstable => "unstable",
            Self::Coincident => "coincident",
            Self::NoIntersection => "no_intersection",
            Self::NoTangent => "no_tangent",
            Self::Degenerate => "degenerate",
            Self::NotRight => "not_right",
            Self::CoordinateRange => "coordinate_range",
            Self::ExpressionPointRange => "expression_point_range",
            Self::GeometryValueUndefined => "geometry_value_undefined",
            Self::ConicParameters => "conic_parameters",
            Self::PathDegenerate => "path_degenerate",
            Self::Region(crate::RegionError::Budget) => "region_budget",
            Self::Region(crate::RegionError::Precision) => "region_precision",
            Self::Region(crate::RegionError::Undefined) => "region_domain",
            Self::Numeric(code) => code,
        }
    }

    pub(super) fn text(self) -> &'static str {
        match self {
            Self::Unstable => msg::unstable_geometry(),
            Self::Coincident => msg::coincident(),
            Self::NoIntersection => msg::no_intersection(),
            Self::NoTangent => msg::no_tangent(),
            Self::Degenerate => msg::degenerate(),
            Self::NotRight => msg::not_right(),
            Self::CoordinateRange => msg::coordinate_system_range(),
            Self::ExpressionPointRange => msg::expression_point_range(),
            Self::GeometryValueUndefined => msg::geometry_value_undefined(),
            Self::ConicParameters => msg::conic_parameters(),
            Self::PathDegenerate => msg::path_degenerate(),
            Self::Region(crate::RegionError::Budget) => msg::region_budget(),
            Self::Region(crate::RegionError::Precision) => msg::region_precision(),
            Self::Region(crate::RegionError::Undefined) => msg::region_domain(),
            Self::Numeric(code) => crate::numeric::EvalError::generic_message(code),
        }
    }
}

fn midpoint([a, b]: [Point; 2]) -> Point {
    (a.0.midpoint(b.0), a.1.midpoint(b.1))
}

impl Construction {
    pub(super) fn construct(&self, kind: &Kind) -> ResultShape {
        // A missing input hides its dependents until it recovers. Diagnose
        // only the construction where the geometry first became undefined.
        let Some(result) = self.construct_available(kind) else {
            return ResultShape::default();
        };
        if result.shape.is_some_and(|s| !s.finite()) {
            return ResultShape {
                shape: None,
                warning: Some(Warning::Unstable),
                bound: None,
                path: None,
                region: None,
            };
        }
        result
    }

    fn construct_available(&self, kind: &Kind) -> Option<ResultShape> {
        let point = |name: &str| match self.shape(name)? {
            Shape::Point(p) => Some(p),
            _ => None,
        };
        let pair = |[a, b]: &[String; 2]| Some([point(a)?, point(b)?]);
        let triple = |[a, b, c]: &[String; 3]| Some([point(a)?, point(b)?, point(c)?]);
        let scalar = |name: &str| match self.shape(name)? {
            Shape::Scalar(v) => Some(v),
            _ => None,
        };
        let function = |name: &str| self.bound_function(name);
        let numeric_available = |name: &String| {
            matches!(
                self.shape(name),
                Some(Shape::Scalar(_) | Shape::FunctionDefinition)
            )
        };
        let mut warning = None;
        let mut bound = None;
        let mut path = None;
        let mut region = None;
        let shape = match kind {
            Kind::Point(x, y) => Some(Shape::Point((*x, *y))),
            Kind::Path { spec, inputs } => {
                let points = inputs
                    .iter()
                    .map(|name| point(name))
                    .collect::<Option<Vec<_>>>()?;
                if let Some(value) = spec.build(&points) {
                    path = Some(Arc::new(value));
                    Some(Shape::Path)
                } else {
                    warning = Some(Warning::PathDegenerate);
                    None
                }
            }
            Kind::Region { spec, inputs } => {
                use crate::{RegionError, RegionGeometry, RegionSpec};
                let boundary = |name: &str| -> Option<Result<RegionGeometry, RegionError>> {
                    Some(match self.shape(name)? {
                        Shape::Region => Ok((*self.region(name)?).clone()),
                        Shape::Path => RegionGeometry::from_path(self.path(name)?.as_ref()),
                        Shape::Circle(c) => RegionGeometry::from_circle(c.center, c.radius),
                        Shape::Triangle(c) => RegionGeometry::from_triangle(c),
                        _ => Err(RegionError::Undefined),
                    })
                };
                let result = match spec {
                    RegionSpec::Boolean(op) => {
                        let mut values = inputs
                            .iter()
                            .map(|name| boundary(name))
                            .collect::<Option<Vec<_>>>()?
                            .into_iter();
                        let seed = values.next().expect("region operand");
                        seed.and_then(|first| {
                            values
                                .try_fold(first, |a, value| value.and_then(|b| a.combine(&b, *op)))
                        })
                    }
                    RegionSpec::Inequality {
                        expression,
                        relation,
                    } => {
                        let Shape::Coordinates(cs) = self.shape(&inputs[0])? else {
                            return None;
                        };
                        if !inputs[1..].iter().all(numeric_available) {
                            return None;
                        }
                        match expression.expanded_node_count(function) {
                            Some(cost) => crate::geometry::inequality(
                                cs,
                                *relation,
                                cost,
                                |(x, y)| {
                                    expression
                                        .eval_local_with_functions(
                                            "x",
                                            x,
                                            |n| if n == "y" { Some(y) } else { scalar(n) },
                                            function,
                                        )
                                        .ok()
                                },
                                |x, y| {
                                    expression
                                        .enclosure_region_with_functions(x, y, scalar, function)
                                },
                            ),
                            None => Err(RegionError::Budget),
                        }
                    }
                };
                match result {
                    Ok(value) => {
                        region = Some(Arc::new(value));
                        Some(Shape::Region)
                    }
                    Err(error) => {
                        warning = Some(Warning::Region(error));
                        None
                    }
                }
            }
            Kind::NamedFunction { expression, inputs } => {
                // Capture only evaluated scalar values. The immutable closure
                // is derived state: changing either body or capture invalidates
                // every caller even though the Shape marker stays identical.
                let captures = inputs
                    .iter()
                    .map(|name| Some((name.clone(), scalar(name)?)))
                    .collect::<Option<BTreeMap<_, _>>>()?;
                bound = Some(Arc::new(BoundFunction::new(expression.clone(), captures)));
                Some(Shape::FunctionDefinition)
            }
            Kind::GeometryValue { accessor, target } => {
                let value = accessor.evaluate(self.shape(target)?);
                if value.is_none() {
                    warning = Some(Warning::GeometryValueUndefined);
                }
                value.map(Shape::Scalar)
            }
            Kind::ExpressionPoint {
                x_expression,
                y_expression,
                inputs,
            } => {
                if !inputs.iter().all(numeric_available) {
                    return None;
                }
                match x_expression
                    .eval_with_functions(None, scalar, function)
                    .and_then(|x| {
                        y_expression
                            .eval_with_functions(None, scalar, function)
                            .map(|y| (x, y))
                    }) {
                    Ok((x, y))
                        if crate::syntax::coordinate(x).is_ok()
                            && crate::syntax::coordinate(y).is_ok() =>
                    {
                        Some(Shape::Point((x, y)))
                    }
                    Ok(_) => {
                        warning = Some(Warning::ExpressionPointRange);
                        None
                    }
                    Err(error) => {
                        warning = Some(Warning::Numeric(error.code()));
                        None
                    }
                }
            }
            Kind::Slider { value, .. } => Some(Shape::Scalar(*value)),
            Kind::Scalar { expression, inputs } => {
                // Missing dependencies hide descendants without duplicate warnings.
                if !inputs.iter().all(numeric_available) {
                    return None;
                }
                match expression.eval_with_functions(None, scalar, function) {
                    Ok(value) => Some(Shape::Scalar(value)),
                    Err(error) => {
                        warning = Some(Warning::Numeric(error.code()));
                        None
                    }
                }
            }
            Kind::Coordinates {
                origin,
                x_range,
                y_range,
                scale,
            } => {
                let coordinates =
                    crate::plot::CoordinateSystem::new(point(origin)?, *x_range, *y_range, *scale);
                if coordinates.is_none() {
                    warning = Some(Warning::CoordinateRange);
                }
                coordinates.map(Shape::Coordinates)
            }
            Kind::Conic {
                form,
                expressions,
                inputs,
            } => {
                let Shape::Coordinates(_) = self.shape(&inputs[0])? else {
                    return None;
                };
                if !inputs[1..].iter().all(numeric_available) {
                    return None;
                }
                let values = expressions
                    .iter()
                    .map(|expr| expr.eval_with_functions(None, scalar, function))
                    .collect::<Result<Vec<_>, _>>();
                match values {
                    Ok(values) => match crate::plot::Conic::new(*form, &values) {
                        Some(conic) => Some(Shape::Conic(conic)),
                        None => {
                            warning = Some(Warning::ConicParameters);
                            None
                        }
                    },
                    Err(error) => {
                        warning = Some(Warning::Numeric(error.code()));
                        None
                    }
                }
            }
            Kind::Implicit { inputs, .. } => {
                let Shape::Coordinates(_) = self.shape(&inputs[0])? else {
                    return None;
                };
                if !inputs[1..].iter().all(numeric_available) {
                    return None;
                }
                Some(Shape::Implicit)
            }
            Kind::Function { inputs, .. }
            | Kind::Parametric { inputs, .. }
            | Kind::Polar { inputs, .. } => {
                let Shape::Coordinates(_) = self.shape(&inputs[0])? else {
                    return None;
                };
                if !inputs[1..].iter().all(numeric_available) {
                    return None;
                }
                // The adaptive sampler evaluates the expression within the
                // requested window; the scene holds only one named function.
                Some(Shape::Function)
            }
            Kind::Midpoint(names) => Some(Shape::Point(midpoint(pair(names)?))),
            Kind::Legend { inputs, .. } => Some(Shape::Formula(point(&inputs[0])?)),
            // A curve's equation is a valid annotation even when its numeric
            // dependencies or sampled domain currently have no defined values.
            Kind::CurveLabel { inputs } => Some(Shape::Formula(point(&inputs[0])?)),
            Kind::Formula { anchor, .. } | Kind::Text { anchor, .. } | Kind::Measure(anchor) => {
                let target = self.shape(anchor)?;
                if matches!(kind, Kind::Measure(_)) && target.measurement().is_none() {
                    warning = Some(Warning::Unstable);
                    None
                } else {
                    Some(Shape::Formula(match target {
                        Shape::Point(p) => p,
                        Shape::Segment(pair) | Shape::Arrow(pair) => midpoint(pair),
                        Shape::Circle(c) => (c.center.0 + c.radius, c.center.1),
                        Shape::Angle([_, vertex, _], _) => vertex,
                        Shape::Triangle([a, b, c]) => {
                            ((a.0 + b.0 + c.0) / 3., (a.1 + b.1 + c.1) / 3.)
                        }
                        _ => unreachable!("compiled label anchor"),
                    }))
                }
            }
            Kind::Segment(names)
            | Kind::Axis { ends: names, .. }
            | Kind::Arrow(names)
            | Kind::Line(names)
            | Kind::Circle(names) => {
                let [a, b] = pair(names)?;
                if a == b {
                    warning = Some(Warning::Coincident);
                    None
                } else if matches!(kind, Kind::Segment(_) | Kind::Axis { .. }) {
                    Some(Shape::Segment([a, b]))
                } else if matches!(kind, Kind::Arrow(_)) {
                    Some(Shape::Arrow([a, b]))
                } else if matches!(kind, Kind::Line(_)) {
                    Some(Shape::Line([a, b]))
                } else {
                    Some(Shape::Circle(Circle {
                        center: a,
                        radius: (a.0 - b.0).hypot(a.1 - b.1),
                    }))
                }
            }
            Kind::Intersect([a, b], branch) => {
                let intersection = self.shape(a)?.intersect(self.shape(b)?, *branch);
                if intersection.is_none() {
                    warning = Some(Warning::NoIntersection);
                }
                intersection.map(Shape::Point)
            }
            Kind::Common([a, b, c]) => {
                let intersection = Shape::common([self.shape(a)?, self.shape(b)?, self.shape(c)?]);
                if intersection.is_none() {
                    warning = Some(Warning::NoIntersection);
                }
                intersection.map(Shape::Point)
            }
            Kind::Foot([p, s]) => Some(Shape::Point(self.shape(s)?.axis()?.foot(point(p)?))),
            Kind::Parallel([p, s]) | Kind::Perpendicular([p, s]) => {
                let perpendicular = matches!(kind, Kind::Perpendicular(_));
                Some(Shape::Line(
                    self.shape(s)?.axis()?.through(point(p)?, perpendicular),
                ))
            }
            Kind::LineBisector([a, b], branch) => {
                let bisector = self
                    .shape(a)?
                    .axis()?
                    .directed_bisector(self.shape(b)?.axis()?, *branch);
                if bisector.is_none() {
                    warning = Some(Warning::Degenerate);
                }
                bisector.map(Shape::Line)
            }
            Kind::Tangent([p, c], branch) => {
                let Shape::Circle(circle) = self.shape(c)? else {
                    return None;
                };
                let tangent = circle.tangent(point(p)?, *branch);
                if tangent.is_none() {
                    warning = Some(Warning::NoTangent);
                }
                tangent.map(Shape::Line)
            }
            Kind::Bisector(names) | Kind::Angle(names) | Kind::RightAngle(names) => {
                let corners = triple(names)?;
                let right = matches!(kind, Kind::RightAngle(_));
                match Angle::new(corners) {
                    None => {
                        warning = Some(Warning::Degenerate);
                        None
                    }
                    Some(a) if right && !a.is_right() => {
                        warning = Some(Warning::NotRight);
                        None
                    }
                    Some(a) if matches!(kind, Kind::Bisector(_)) => Some(Shape::Line(a.bisector())),
                    Some(_) => Some(Shape::Angle(corners, right)),
                }
            }
            Kind::Ticks(s, count) | Kind::ParallelMark(s, count) => {
                let (Shape::Segment(pair) | Shape::Arrow(pair)) = self.shape(s)? else {
                    return None;
                };
                Some(Shape::Ticks(
                    pair,
                    *count,
                    matches!(kind, Kind::ParallelMark(..)),
                ))
            }
            Kind::Triangle(names) | Kind::Incircle(names) | Kind::Circumcircle(names) => {
                let corners = triple(names)?;
                let pair = circles(corners);
                if pair.is_none() {
                    warning = Some(Warning::Degenerate);
                }
                match kind {
                    Kind::Triangle(_) => Some(Shape::Triangle(corners)),
                    Kind::Incircle(_) => pair.map(|(inner, _)| Shape::Circle(inner)),
                    _ => pair.map(|(_, outer)| Shape::Circle(outer)),
                }
            }
        };
        Some(ResultShape {
            shape,
            warning,
            bound,
            path,
            region,
        })
    }
}
