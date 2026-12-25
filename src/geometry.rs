pub type Point = (f64, f64);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub center: Point,
    pub radius: f64,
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
}
