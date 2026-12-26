//! Geometric evaluation in world coordinates. Projection and typesetting never enter this layer.
use crate::geometry::circles;
use crate::{messages as msg, Circle, Declaration, Kind, Point, Scene};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Point(Point),
    Segment([Point; 2]),
    Triangle([Point; 3]),
    Circle(Circle),
}

#[derive(Clone, Copy, PartialEq)]
struct ResultShape {
    shape: Option<Shape>,
    warning: Option<&'static str>,
}

#[derive(Clone, Default)]
pub(crate) struct Construction(BTreeMap<String, ResultShape>);

impl Construction {
    pub fn shape(&self, name: &str) -> Option<Shape> {
        self.0.get(name)?.shape
    }

    pub fn warnings(&self) -> Vec<String> {
        self.0
            .iter()
            .filter_map(|(name, v)| v.warning.map(|s| msg::warning(name, s)))
            .collect()
    }

    pub fn evaluate(decls: &[Declaration], order: &[usize], previous: Option<&Scene>) -> Self {
        let mut result = Self::default();
        let old: BTreeMap<_, _> = previous
            .iter()
            .flat_map(|s| s.decls.iter())
            .map(|d| (&d.name, &d.kind))
            .collect();
        for &index in order {
            let Declaration { name, kind } = &decls[index];
            // Reuse independent branches, including those following an unchanged midpoint.
            let cached = previous
                .filter(|s| {
                    old.get(name) == Some(&kind)
                        && kind
                            .references()
                            .iter()
                            .all(|n| s.shape(n) == result.shape(n))
                })
                .and_then(|s| s.geometry.0.get(name))
                .copied();
            let value = cached.unwrap_or_else(|| result.construct(kind));
            result.0.insert(name.clone(), value);
        }
        result
    }

    fn construct(&self, kind: &Kind) -> ResultShape {
        let point = |name: &String| match self.0[name].shape {
            Some(Shape::Point(p)) => p,
            _ => unreachable!("compiled point dependency"),
        };
        let mut warning = None;
        let shape = match kind {
            Kind::Point(x, y) => Some(Shape::Point((*x, *y))),
            Kind::Midpoint(names) => {
                let [a, b] = names.each_ref().map(point);
                Some(Shape::Point(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)))
            }
            Kind::Segment(names) | Kind::Circle(names) => {
                let [a, b] = names.each_ref().map(point);
                if a == b {
                    warning = Some(msg::coincident());
                    None
                } else if matches!(kind, Kind::Segment(_)) {
                    Some(Shape::Segment([a, b]))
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
