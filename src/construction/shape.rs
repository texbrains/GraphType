//! World-space evaluated shapes, finite checks and incidence operations.
use crate::geometry::Axis;
use crate::{Circle, Point};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Point(Point),
    Scalar(f64),
    Coordinates(crate::plot::CoordinateSystem),
    Function,
    Conic(crate::plot::Conic),
    Implicit,
    FunctionDefinition,
    Path,
    Region,
    Segment([Point; 2]),
    Arrow([Point; 2]),
    Line([Point; 2]),
    Angle([Point; 3], bool),
    Ticks([Point; 2], u8, bool),
    Formula(Point),
    Triangle([Point; 3]),
    Circle(Circle),
}

impl Shape {
    pub(super) fn axis(self) -> Option<Axis> {
        match self {
            Self::Line(pair) => Axis::new(pair, false),
            Self::Segment(pair) | Self::Arrow(pair) => Axis::new(pair, true),
            _ => None,
        }
    }

    pub(super) fn intersect(self, other: Self, branch: u8) -> Option<Point> {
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
    pub(super) fn common(curves: [Self; 3]) -> Option<Point> {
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

    pub(super) fn finite(self) -> bool {
        let valid = |(x, y): Point| x.is_finite() && y.is_finite();
        match self {
            Self::Point(p) | Self::Formula(p) => valid(p),
            Self::Scalar(v) => v.is_finite(),
            Self::Coordinates(c) => valid(c.origin) && c.corners().into_iter().all(valid),
            Self::Function
            | Self::Conic(_)
            | Self::Implicit
            | Self::FunctionDefinition
            | Self::Path
            | Self::Region => true,
            Self::Circle(c) => valid(c.center) && c.radius.is_finite() && c.radius > 0.,
            Self::Line([p, q]) | Self::Segment([p, q]) | Self::Arrow([p, q]) => {
                (q.0 - p.0).hypot(q.1 - p.1).is_finite() && p != q
            }
            Self::Triangle(_) | Self::Angle(..) | Self::Ticks(..) => true,
        }
    }
}
