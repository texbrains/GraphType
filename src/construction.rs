//! Geometric evaluation in world coordinates. Projection and typesetting never enter this layer.
use crate::geometry::{circles, Angle, Axis};
use crate::{messages as msg, Circle, Declaration, Kind, Point, Scene};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Point(Point),
    Scalar(f64),
    Coordinates(crate::plot::CoordinateSystem),
    Function,
    Segment([Point; 2]),
    Arrow([Point; 2]),
    Line([Point; 2]),
    Angle([Point; 3], bool),
    Ticks([Point; 2], u8, bool),
    Formula(Point),
    Triangle([Point; 3]),
    Circle(Circle),
}

fn midpoint([a, b]: [Point; 2]) -> Point {
    (a.0.midpoint(b.0), a.1.midpoint(b.1))
}

impl Shape {
    fn axis(self) -> Option<Axis> {
        match self {
            Self::Line(pair) => Axis::new(pair, false),
            Self::Segment(pair) | Self::Arrow(pair) => Axis::new(pair, true),
            _ => None,
        }
    }

    fn intersect(self, other: Self, branch: u8) -> Option<Point> {
        match (self, other) {
            (Self::Circle(a), Self::Circle(b)) => a.intersect(b, branch),
            (Self::Circle(c), line) | (line, Self::Circle(c)) => {
                line.axis()?.intersect_circle(c, branch)
            }
            (a, b) if branch == 1 => a.axis()?.intersect(b.axis()?),
            _ => None,
        }
    }

    fn contains(self, p: Point) -> bool {
        match self {
            Self::Circle(c) => c.contains_point(p),
            other => other.axis().is_some_and(|a| a.contains_point(p)),
        }
    }

    // Select by incidence rather than a fixed left/right branch.
    // Coincident pairs provide no candidates, so try the other pairs.
    // A pair with two valid roots is ambiguous and must not choose one.
    fn common(curves: [Self; 3]) -> Option<Point> {
        for (i, j, k) in [(0, 1, 2), (0, 2, 1), (1, 2, 0)] {
            let mut roots = (1..=2)
                .filter_map(|branch| curves[i].intersect(curves[j], branch))
                .filter(|&p| curves[k].contains(p));
            if let Some(p) = roots.next() {
                return roots.next().is_none().then_some(p);
            }
        }
        None
    }

    fn finite(self) -> bool {
        let valid = |(x, y): Point| x.is_finite() && y.is_finite();
        match self {
            Self::Point(p) | Self::Formula(p) => valid(p),
            Self::Scalar(v) => v.is_finite(),
            Self::Coordinates(c) => valid(c.origin) && c.corners().into_iter().all(valid),
            Self::Function => true,
            Self::Circle(c) => valid(c.center) && c.radius.is_finite() && c.radius > 0.,
            Self::Line([p, q]) | Self::Segment([p, q]) | Self::Arrow([p, q]) => {
                (q.0 - p.0).hypot(q.1 - p.1).is_finite() && p != q
            }
            Self::Triangle(_) | Self::Angle(..) | Self::Ticks(..) => true,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct ResultShape {
    shape: Option<Shape>,
    warning: Option<Warning>,
}

#[derive(Clone, Copy, PartialEq)]
enum Warning {
    Unstable,
    Coincident,
    NoIntersection,
    NoTangent,
    Degenerate,
    NotRight,
    CoordinateRange,
    Numeric(&'static str),
}

impl Warning {
    fn code(self) -> &'static str {
        match self {
            Self::Unstable => "unstable",
            Self::Coincident => "coincident",
            Self::NoIntersection => "no_intersection",
            Self::NoTangent => "no_tangent",
            Self::Degenerate => "degenerate",
            Self::NotRight => "not_right",
            Self::CoordinateRange => "coordinate_range",
            Self::Numeric(code) => code,
        }
    }

    fn text(self) -> &'static str {
        match self {
            Self::Unstable => msg::unstable_geometry(),
            Self::Coincident => msg::coincident(),
            Self::NoIntersection => msg::no_intersection(),
            Self::NoTangent => msg::no_tangent(),
            Self::Degenerate => msg::degenerate(),
            Self::NotRight => msg::not_right(),
            Self::CoordinateRange => msg::coordinate_system_range(),
            Self::Numeric(code) => crate::numeric::EvalError::generic_message(code),
        }
    }
}

/// Indices refer to source order. Each outgoing edge holds the dependent's
/// position in the evaluation order, so a shared descendant runs only once.
#[derive(Default)]
struct Plan {
    indices: BTreeMap<String, usize>,
    order: Vec<usize>,
    dependents: Vec<Vec<usize>>,
}

impl Plan {
    fn new(decls: &[Declaration], order: Vec<usize>) -> Self {
        let indices: BTreeMap<_, _> = decls
            .iter()
            .enumerate()
            .map(|(i, d)| (d.name.clone(), i))
            .collect();
        let mut dependents = vec![Vec::new(); decls.len()];
        for (rank, &index) in order.iter().enumerate() {
            for parent in decls[index].kind.references() {
                dependents[indices[parent]].push(rank);
            }
        }
        Self {
            indices,
            order,
            dependents,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Construction {
    plan: Arc<Plan>,
    results: Vec<ResultShape>,
}

impl Construction {
    pub fn index(&self, name: &str) -> Option<usize> {
        self.plan.indices.get(name).copied()
    }

    pub fn shape(&self, name: &str) -> Option<Shape> {
        self.results[self.index(name)?].shape
    }

    /// Follow every downstream reference, including currently degenerate shapes.
    /// Return declaration indices so the result is in source order even with forward references.
    pub fn dependents(&self, index: usize) -> BTreeSet<usize> {
        self.dependents_of(&[index])
    }

    /// Traverse the union of descendants once, including shared branches.
    /// Exclude the selected roots, preserving declaration order.
    pub fn dependents_of(&self, indices: &[usize]) -> BTreeSet<usize> {
        let mut found: BTreeSet<_> = indices.iter().copied().collect();
        let mut pending: Vec<_> = found.iter().copied().collect();
        while let Some(parent) = pending.pop() {
            for &rank in &self.plan.dependents[parent] {
                let child = self.plan.order[rank];
                if found.insert(child) {
                    pending.push(child);
                }
            }
        }
        for index in indices {
            found.remove(index);
        }
        found
    }

    pub fn warnings(&self) -> Vec<String> {
        self.plan
            .indices
            .iter()
            .filter_map(|(name, &index)| {
                self.results[index]
                    .warning
                    .map(|s| msg::warning(name, s.text()))
            })
            .collect()
    }

    pub fn warning_code(&self, index: usize) -> Option<&'static str> {
        self.results.get(index)?.warning.map(Warning::code)
    }

    pub fn evaluate(decls: &[Declaration], order: Vec<usize>, previous: Option<&Scene>) -> Self {
        let _profile = crate::profile::span("rust_dependency_evaluate");
        let mut result = Self {
            plan: Arc::new(Plan::new(decls, order)),
            results: vec![ResultShape::default(); decls.len()],
        };
        for &index in &result.plan.order {
            let Declaration { name, kind, .. } = &decls[index];
            let cached = previous.and_then(|s| {
                let old = s.geometry.index(name)?;
                (s.decls[old].kind == *kind
                    && kind
                        .references()
                        .iter()
                        .all(|n| s.shape(n) == result.shape(n)))
                .then(|| s.geometry.results[old])
            });
            result.results[index] = cached.unwrap_or_else(|| result.construct(kind));
        }
        result
    }

    /// Reuse the plan across drags. Stop propagating when a computed point
    /// is unchanged, e.g. when rounding absorbs a tiny change in its parent.
    pub fn move_point(&mut self, index: usize, decls: &[Declaration]) {
        self.move_points(&[index], decls);
    }

    /// Set every changed free point before recomputing the union of its descendants.
    pub fn move_points(&mut self, indices: &[usize], decls: &[Declaration]) {
        let _profile = crate::profile::span("rust_dependency_evaluate");
        let mut pending: BTreeSet<usize> = BTreeSet::new();
        for &index in indices {
            self.results[index] = self.construct(&decls[index].kind);
            pending.extend(&self.plan.dependents[index]);
        }
        while let Some(rank) = pending.pop_first() {
            let next = self.plan.order[rank];
            let value = self.construct(&decls[next].kind);
            if self.results[next] != value {
                self.results[next] = value;
                pending.extend(&self.plan.dependents[next]);
            }
        }
    }

    fn construct(&self, kind: &Kind) -> ResultShape {
        // A missing input hides its dependents until it recovers. Diagnose
        // only the construction where the geometry first became undefined.
        let Some(result) = self.construct_available(kind) else {
            return ResultShape::default();
        };
        if result.shape.is_some_and(|s| !s.finite()) {
            return ResultShape {
                shape: None,
                warning: Some(Warning::Unstable),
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
        let mut warning = None;
        let shape = match kind {
            Kind::Point(x, y) => Some(Shape::Point((*x, *y))),
            Kind::Scalar { expression, inputs } => {
                // Missing dependencies hide descendants without duplicate warnings.
                if !inputs.iter().all(|name| scalar(name).is_some()) {
                    return None;
                }
                match expression.eval(None, scalar) {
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
            Kind::Function { inputs, .. } => {
                let Shape::Coordinates(_) = self.shape(&inputs[0])? else {
                    return None;
                };
                if !inputs[1..].iter().all(|name| scalar(name).is_some()) {
                    return None;
                }
                // The adaptive sampler evaluates the expression within the
                // requested window; the scene holds only one named function.
                Some(Shape::Function)
            }
            Kind::Midpoint(names) => Some(Shape::Point(midpoint(pair(names)?))),
            Kind::Legend { inputs, .. } => Some(Shape::Formula(point(&inputs[0])?)),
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
        Some(ResultShape { shape, warning })
    }
}
