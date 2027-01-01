//! Circle intersections, tangency and triangle-derived circles.
use super::{delta, left, offset, through, unit, Point, EPS};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub center: Point,
    pub radius: f64,
}

pub(super) fn half_chord(radius: f64, distance: f64) -> Option<f64> {
    let ratio = distance / radius;
    if ratio > 1. + EPS {
        None
    } else if ratio >= 1. - EPS {
        Some(0.)
    } else {
        Some(radius * ((1. - ratio) * (1. + ratio)).sqrt())
    }
}

/// Coordinate spacing, not a global world-distance epsilon. The next value
/// differs by at most one representable step at this magnitude.
fn coordinate_ulp(p: Point) -> f64 {
    let value = p.0.abs().max(p.1.abs());
    let next = value.next_up();
    if next.is_finite() {
        next - value
    } else {
        value - value.next_down()
    }
}

/// Accept a tangent candidate only if the representable point is on both
/// circumferences to the classification tolerance plus its own projection
/// rounding. Cap each residual relative to its radius; a point rounded onto
/// the circle center cannot be mistaken for its boundary.
fn tangent_candidate(
    small: Circle,
    large: Circle,
    axis: Point,
    along: f64,
    tolerance: f64,
) -> Option<Point> {
    let p = offset(small.center, axis, along);
    [small, large]
        .into_iter()
        .all(|circle| {
            let relative = delta(circle.center, p);
            let residual = (relative.0.hypot(relative.1) - circle.radius).abs();
            let point_rounding = 2. * coordinate_ulp(p).max(coordinate_ulp(circle.center));
            residual <= (tolerance + point_rounding).min(circle.radius * 1e-6)
        })
        .then_some(p)
}

impl Circle {
    pub(crate) fn contains_point(self, p: Point) -> bool {
        let v = delta(self.center, p);
        let roundoff = 32.
            * f64::EPSILON
            * p.0
                .abs()
                .max(p.1.abs())
                .max(self.center.0.abs())
                .max(self.center.1.abs());
        (v.0.hypot(v.1) - self.radius).abs() <= (8. * EPS * self.radius).max(roundoff)
    }

    pub(crate) fn intersect(self, other: Self, branch: u8) -> Option<Point> {
        let v = delta(self.center, other.center);
        let u = unit(v)?;
        let d = v.0.hypot(v.1);
        let (small, large, axis) = if self.radius <= other.radius {
            (self, other, u)
        } else {
            (other, self, (-u.0, -u.1))
        };
        let (r, s) = (small.radius, large.radius);
        // Derived circles have rounded world-coordinate centers, and a
        // center-to-point radius can inherit endpoint rounding. At a large
        // translation these errors may exceed the local ratio tolerance.
        // Only the near-tangent/coincident classification gets a small ULP
        // allowance, capped relative to the smaller radius so unresolved
        // sub-coordinate-scale geometry cannot become a spurious contact.
        let coordinate_error =
            (4. * coordinate_ulp(self.center).max(coordinate_ulp(other.center))).min(r * 1e-6);
        let tolerance = (EPS * r).max(16. * f64::EPSILON * s).max(coordinate_error);
        // Factor the external/internal gaps before dividing by d. In
        // particular s-r is well conditioned when the circles nearly coincide.
        let gap = d - s;
        let external = gap - r;
        let internal = d - (s - r);
        if d <= tolerance || external > tolerance || internal < -tolerance {
            return None;
        }
        if external.abs() <= tolerance {
            return if branch == 1 {
                tangent_candidate(small, large, axis, r, tolerance)
            } else {
                None
            };
        }
        if internal.abs() <= tolerance {
            return if branch == 1 {
                tangent_candidate(small, large, axis, -r, tolerance)
            } else {
                None
            };
        }
        // Work on the smaller circle. Factor the closest pair of squared lengths.
        let along = if d < r {
            0.5 * (d + (r - s) / d * (r + s))
        } else {
            0.5 * (gap * (1. + s / d) + r / d * r)
        };
        let half = half_chord(r, along.abs())?;
        if half == 0. && branch == 2 {
            return None;
        }
        let foot = offset(small.center, axis, along);
        Some(offset(
            foot,
            left(u),
            if branch == 1 { half } else { -half },
        ))
    }

    pub(crate) fn tangent(self, p: Point, branch: u8) -> Option<[Point; 2]> {
        let v = delta(self.center, p);
        let radial = unit(v)?;
        let distance = v.0.hypot(v.1);
        let length = half_chord(distance, self.radius)?;
        if length == 0. && branch == 2 {
            return None;
        }
        let side = if branch == 1 { 1. } else { -1. };
        let along = -length / distance;
        let across = side * self.radius / distance;
        let direction = offset((along * radial.0, along * radial.1), left(radial), across);
        Some(through(p, direction))
    }
}

/// Returns the incircle and circumcircle of a nondegenerate triangle.
pub fn circles([a, b, c]: [Point; 3]) -> Option<(Circle, Circle)> {
    let (ux, uy) = (b.0 - a.0, b.1 - a.1);
    let (vx, vy) = (c.0 - a.0, c.1 - a.1);
    let ab = ux.hypot(uy);
    let ac = vx.hypot(vy);
    let bc = (c.0 - b.0).hypot(c.1 - b.1);
    let scale = ab.max(ac).max(bc);
    if scale == 0.0 {
        return None;
    }

    // In longest-side units the absolute cross product is the shortest altitude.
    let (ux, uy) = (ux / scale, uy / scale);
    let (vx, vy) = (vx / scale, vy / scale);
    let cross = ux * vy - uy * vx;
    if cross.abs() <= f64::EPSILON.sqrt() {
        return None;
    }

    let perimeter = ab + ac + bc;
    let (wb, wc) = (ac / perimeter, ab / perimeter);
    let inner = Circle {
        center: (
            a.0 + scale * (wb * ux + wc * vx),
            a.1 + scale * (wb * uy + wc * vy),
        ),
        radius: scale * (cross.abs() * (scale / perimeter)),
    };

    // The perpendicular bisectors give u·offset = |u|²/2 and v·offset = |v|²/2.
    let u2 = ux * ux + uy * uy;
    let v2 = vx * vx + vy * vy;
    let dx = scale * ((u2 * vy - v2 * uy) / (2.0 * cross));
    let dy = scale * ((v2 * ux - u2 * vx) / (2.0 * cross));
    let outer = Circle {
        center: (a.0 + dx, a.1 + dy),
        radius: dx.hypot(dy),
    };
    Some((inner, outer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translated_tangent_allowance_preserves_resolvable_disjoint_and_secant_pairs() {
        let r = 2_f64.powi(-9);
        for origin in [(8192., 8192.), (-8192., -8192.)] {
            let step = coordinate_ulp(origin);
            let base = Circle {
                center: origin,
                radius: r,
            };
            for large_radius in [r, 2. * r] {
                let outer_threshold = r + large_radius;
                let inner_threshold = large_radius - r;
                for (threshold, is_inner) in [(outer_threshold, false), (inner_threshold, true)] {
                    if threshold == 0. {
                        continue;
                    }
                    for signed_steps in [-64., 0., 64.] {
                        let d = threshold + signed_steps * step;
                        let other = Circle {
                            center: (origin.0 + d, origin.1),
                            radius: large_radius,
                        };
                        for (a, b) in [(base, other), (other, base)] {
                            let first = a.intersect(b, 1);
                            let second = a.intersect(b, 2);
                            if signed_steps == 0. {
                                assert!(first.is_some() && second.is_none());
                            } else if (signed_steps < 0.) == is_inner {
                                assert!(
                                    first.is_none() && second.is_none(),
                                    "{origin:?}, {threshold}, {signed_steps}"
                                );
                            } else {
                                let (p, q) = (first.unwrap(), second.unwrap());
                                assert!(p != q);
                                assert!(a.contains_point(p) && b.contains_point(p));
                                assert!(a.contains_point(q) && b.contains_point(q));
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn translated_right_triangle_in_both_orientations() {
        let (a, b, c) = ((9999.0, -9999.0), (9996.0, -9999.0), (9999.0, -9995.0));
        for points in [[a, b, c], [a, c, b], [b, c, a], [c, a, b]] {
            let (inner, outer) = circles(points).unwrap();
            assert_eq!(inner.center, (9998.0, -9998.0));
            assert!((inner.radius - 1.0).abs() < 1e-14);
            assert_eq!(outer.center, (9997.5, -9997.0));
            assert!((outer.radius - 2.5).abs() < 1e-14);
        }
    }

    #[test]
    fn degeneracy_is_relative_to_side_length() {
        let origin = (0.0, 0.0);
        assert!(circles([origin; 3]).is_none());
        for s in [1e-200, 1.0, 1e4] {
            let b = (s, 0.0);
            for c in [b, (0.5 * s, 0.0), (0.5 * s, s * 1e-12)] {
                assert!(circles([origin, b, c]).is_none());
            }
            let (_, outer) = circles([origin, b, (0.0, s)]).unwrap();
            assert!((outer.radius / s - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-14);
        }
    }

    #[test]
    fn intersections_resolve_a_small_circle_near_a_large_rim_in_both_orders() {
        for scale in [1e-100, 1., 1e90] {
            let big = Circle {
                center: (0., 0.),
                radius: scale * 1e8,
            };
            let small = Circle {
                center: (big.radius, 0.),
                radius: scale,
            };
            for (first, second, sign) in [(big, small, 1.), (small, big, -1.)] {
                for branch in [1, 2] {
                    let (x, y) = first.intersect(second, branch).unwrap();
                    assert!((x / big.radius - 1.).abs() < 1e-14);
                    let expected = if branch == 1 { sign } else { -sign };
                    assert!((y / scale - expected).abs() < 1e-12);
                }
            }
        }
    }
}
