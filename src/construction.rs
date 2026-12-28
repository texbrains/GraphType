//! Geometric evaluation in world coordinates. Projection and typesetting never enter this layer.
use crate::geometry::circles;
use crate::{messages as msg, Circle, Declaration, Kind, Point, Scene};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Point(Point),
    Segment([Point; 2]),
    Arrow([Point; 2]),
    Formula(Point),
    Triangle([Point; 3]),
    Circle(Circle),
}

fn midpoint([a, b]: [Point; 2]) -> Point {
    ((a.0 + b.0) / 2., (a.1 + b.1) / 2.)
}

#[derive(Clone, Copy, Default, PartialEq)]
struct ResultShape {
    shape: Option<Shape>,
    warning: Option<&'static str>,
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

    pub fn warnings(&self) -> Vec<String> {
        self.plan
            .indices
            .iter()
            .filter_map(|(name, &index)| self.results[index].warning.map(|s| msg::warning(name, s)))
            .collect()
    }

    pub fn evaluate(decls: &[Declaration], order: Vec<usize>, previous: Option<&Scene>) -> Self {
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
        self.results[index] = self.construct(&decls[index].kind);
        let mut pending: BTreeSet<usize> = self.plan.dependents[index].iter().copied().collect();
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
        let point = |name: &String| match self.shape(name) {
            Some(Shape::Point(p)) => p,
            _ => unreachable!("compiled point dependency"),
        };
        let mut warning = None;
        let shape = match kind {
            Kind::Point(x, y) => Some(Shape::Point((*x, *y))),
            Kind::Midpoint(names) => Some(Shape::Point(midpoint(names.each_ref().map(point)))),
            Kind::Formula { anchor, .. } => self.shape(anchor).map(|target| {
                Shape::Formula(match target {
                    Shape::Point(p) => p,
                    Shape::Segment(pair) | Shape::Arrow(pair) => midpoint(pair),
                    _ => unreachable!("compiled formula anchor"),
                })
            }),
            Kind::Segment(names) | Kind::Arrow(names) | Kind::Circle(names) => {
                let [a, b] = names.each_ref().map(point);
                if a == b {
                    warning = Some(msg::coincident());
                    None
                } else if matches!(kind, Kind::Segment(_)) {
                    Some(Shape::Segment([a, b]))
                } else if matches!(kind, Kind::Arrow(_)) {
                    Some(Shape::Arrow([a, b]))
                } else {
                    Some(Shape::Circle(Circle {
                        center: a,
                        radius: (a.0 - b.0).hypot(a.1 - b.1),
                    }))
                }
            }
            Kind::Triangle(names) | Kind::Incircle(names) | Kind::Circumcircle(names) => {
                let corners = names.each_ref().map(point);
                let pair = circles(corners);
                if pair.is_none() {
                    warning = Some(msg::degenerate());
                }
                match kind {
                    Kind::Triangle(_) => Some(Shape::Triangle(corners)),
                    Kind::Incircle(_) => pair.map(|(inner, _)| Shape::Circle(inner)),
                    _ => pair.map(|(_, outer)| Shape::Circle(outer)),
                }
            }
        };
        ResultShape { shape, warning }
    }
}
