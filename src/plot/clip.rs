//! Segment clipping and overflow-safe interpolation in mathematical units.
use crate::Point;

// Weighted interpolation avoids overflowing b-a near the extreme f64 range.
pub(super) fn interpolate(a: f64, b: f64, t: f64) -> f64 {
    a * (1. - t) + b * t
}

// Clip in mathematical y, not by clamping endpoint values (which would
// produce a false horizontal run along the viewport boundary).
pub(super) fn clip(a: Point, b: Point, [lo, hi]: [f64; 2]) -> Option<[Point; 2]> {
    if (a.1 < lo && b.1 < lo) || (a.1 > hi && b.1 > hi) {
        return None;
    }
    let boundary = |p: Point, q: Point, limit: f64| {
        let mag = p.1.abs().max(q.1.abs()).max(limit.abs());
        let t = ((limit / mag - p.1 / mag) / (q.1 / mag - p.1 / mag)).clamp(0., 1.);
        (interpolate(p.0, q.0, t), limit)
    };
    let left = if a.1 < lo {
        boundary(a, b, lo)
    } else if a.1 > hi {
        boundary(a, b, hi)
    } else {
        a
    };
    let right = if b.1 < lo {
        boundary(b, a, lo)
    } else if b.1 > hi {
        boundary(b, a, hi)
    } else {
        b
    };
    (left != right
        && [left.0, left.1, right.0, right.1]
            .into_iter()
            .all(f64::is_finite))
    .then_some([left, right])
}

/// Clip a finite 2D chord against the mathematical coordinate rectangle.
/// The existing explicit-function y clip is also used after transposing x;
/// intersection points are interpolated, never replaced by arbitrary corners.
pub(super) fn rectangle(a: Point, b: Point, ranges: [[f64; 2]; 2]) -> Option<[Point; 2]> {
    let [a, b] = clip((a.1, a.0), (b.1, b.0), ranges[0])?;
    let [a, b] = clip((a.1, a.0), (b.1, b.0), ranges[1])?;
    // After both intersections, correct any last-bit interpolation rounding
    // at the already clipped x boundary, not the original offscreen geometry.
    let within = |(x, y): Point| (x.clamp(ranges[0][0], ranges[0][1]), y);
    let [a, b] = [within(a), within(b)];
    (a != b).then_some([a, b])
}
