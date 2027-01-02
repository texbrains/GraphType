//! World-space geometry facade and shared vector operations.
mod curve;
mod inequality;
pub use curve::{
    CurveBody, CurveGeometry, CurveOp, ExpressionCurve, FieldGeometry, MAX_CURVE_OPERATIONS,
};
mod path;
mod region;
pub(crate) use inequality::inequality;
pub(crate) use path::serialize_elements;
pub use path::{PathSpec, PathVerb, MAX_PATH_SEGMENTS};
pub use region::{
    RegionError, RegionGeometry, RegionOp, RegionSpec, Relation, MAX_REGIONS, MAX_REGION_EDGES,
    MAX_REGION_INPUTS,
};
mod angle;
mod axis;
mod circle;

pub(crate) use angle::Angle;
pub(crate) use axis::Axis;
pub use circle::{circles, Circle};

pub type Point = (f64, f64);

// Applied to normalized directions and length ratios, never world distances.
const EPS: f64 = 1e-12;

fn delta(a: Point, b: Point) -> Point {
    (b.0 - a.0, b.1 - a.1)
}

fn dot(a: Point, b: Point) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

fn cross(a: Point, b: Point) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn left(u: Point) -> Point {
    (-u.1, u.0)
}

fn offset(p: Point, u: Point, distance: f64) -> Point {
    (p.0 + distance * u.0, p.1 + distance * u.1)
}

fn unit(u: Point) -> Option<Point> {
    let length = u.0.hypot(u.1);
    (length > 0. && length.is_finite()).then(|| (u.0 / length, u.1 / length))
}

fn through(p: Point, u: Point) -> [Point; 2] {
    // Preserve the direction when the anchor is far from the origin.
    [p, offset(p, u, p.0.abs().max(p.1.abs()).max(1.))]
}
