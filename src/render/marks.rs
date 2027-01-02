//! Build clipped lines, annotation strokes and arrowheads in paper coordinates.
use super::{Graphic, Handle, Ink, InkKind};
use crate::paint::Paint;
use crate::placement::{around, Bounds, Obstacle};
use crate::{messages as msg, Scene, Shape};
use crate::{ArrowStyle, Frame, Point};
use std::sync::Arc;

/// Intersect the infinite line with the page, independent of its defining points' distance.
pub(super) fn clipped(
    [a, b]: [Point; 2],
    [left, top, right, bottom]: Bounds,
) -> Option<[Point; 2]> {
    let (x, y) = a;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let span = dx.abs().max(dy.abs());
    if !span.is_finite() || span == 0. {
        return None;
    }
    let (dx, dy) = (dx / span, dy / span);
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for (origin, delta, min, max) in [(x, dx, left, right), (y, dy, top, bottom)] {
        if delta == 0. {
            if !(min..=max).contains(&origin) {
                return None;
            }
        } else {
            let (p, q) = ((min - origin) / delta, (max - origin) / delta);
            lo = lo.max(p.min(q));
            hi = hi.min(p.max(q));
        }
    }
    (lo < hi).then(|| {
        [lo, hi].map(|t| {
            (
                dx.mul_add(t, x).clamp(left, right),
                dy.mul_add(t, y).clamp(top, bottom),
            )
        })
    })
}

fn angle([a, b, c]: [Point; 3], right: bool) -> Vec<Point> {
    let toward = |p: Point| (p.0 - b.0, p.1 - b.1);
    let (u, v) = (toward(a), toward(c));
    let extent = u.0.hypot(u.1).min(v.0.hypot(v.1));
    let start = u.1.atan2(u.0);
    let sweep = (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1);
    let radius = (extent * 0.38).min(if right { 16. } else { 32. });
    let at = |t: f64| (b.0 + radius * t.cos(), b.1 + radius * t.sin());
    if right {
        let (p, q) = (at(start), at(start + sweep));
        return vec![p, (p.0 + q.0 - b.0, p.1 + q.1 - b.1), q];
    }
    let count = (sweep.abs() * 12.).ceil().max(1.) as usize;
    (0..=count)
        .map(|i| at(start + sweep * i as f64 / count as f64))
        .collect()
}

fn ticks([a, b]: [Point; 2], count: u8, parallel: bool) -> Vec<Vec<Point>> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy);
    let scale = length.min(42.) / 42.;
    if length == 0. {
        return vec![vec![a, b]];
    }
    let (u, v) = (dx / length, dy / length);
    let at = |x: f64, y: f64| {
        (
            a.0.midpoint(b.0) + scale * (x * u - y * v),
            a.1.midpoint(b.1) + scale * (x * v + y * u),
        )
    };
    (0..count)
        .map(|i| {
            let x = (f64::from(i) - f64::from(count - 1) * 0.5) * 7.;
            if parallel {
                vec![at(x - 4., -6.), at(x + 4., 0.), at(x - 4., 6.)]
            } else {
                vec![at(x, -7.), at(x, 7.)]
            }
        })
        .collect()
}

struct Arrow {
    vertices: [Point; 4],
    tail: Option<[Point; 2]>,
}

fn arrow(
    mut points: [Point; 2],
    mut end_insets: [f64; 2],
    style: ArrowStyle,
    width: f64,
    obstacles: &mut Vec<Obstacle>,
) -> Arrow {
    if style == ArrowStyle::Start {
        points.reverse();
        end_insets.reverse();
    }
    let [a, b] = points;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy);
    let (u, v) = (dx / length, dy / length);
    let both = style == ArrowStyle::Both;
    let start = if both {
        end_insets[0].min(length * 0.2)
    } else {
        0.
    };
    let end = end_insets[1].min(length * 0.2);
    let size = (12. + 2. * width).min((length - start - end) * if both { 0.42 } else { 0.45 });
    let at = |s: f64| (a.0 + u * s, a.1 + v * s);
    let mut wings = |distance: f64| {
        let p = at(distance);
        obstacles.push(Obstacle::Dot(p, size * 0.42));
        [-0.42, 0.42].map(|k| (p.0 - size * v * k, p.1 + size * u * k))
    };
    let [left, right] = wings(length - end - size);
    Arrow {
        vertices: [at(start), at(length - end), left, right],
        tail: both.then(|| wings(start + size)),
    }
}

/// Project the actual control points, preserving precision around the
/// frame center. Shared by the retained-ink cache and native path drawing.
pub(super) fn project_path(
    scene: &Scene,
    frame: Frame,
    order: usize,
) -> Result<kurbo::BezPath, String> {
    let decl = &scene.decls[order];
    let crate::Kind::Path { spec, inputs } = &decl.kind else {
        let path = scene
            .path_geometry(&decl.name)
            .ok_or_else(|| msg::path_undefined(&decl.name))?;
        let mut out = kurbo::BezPath::new();
        for e in path.elements() {
            use kurbo::PathEl::*;
            let p = |v: kurbo::Point| {
                let q = frame.project((v.x, v.y));
                kurbo::Point::new(q.0, q.1)
            };
            match *e {
                MoveTo(a) => out.move_to(p(a)),
                LineTo(a) => out.line_to(p(a)),
                QuadTo(a, b) => out.quad_to(p(a), p(b)),
                CurveTo(a, b, c) => out.curve_to(p(a), p(b), p(c)),
                ClosePath => out.close_path(),
            }
        }
        return Ok(out);
    };
    let points = inputs
        .iter()
        .map(|name| {
            if let Some(Shape::Point(p)) = scene.shape(name) {
                Some(frame.project(p))
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| msg::path_undefined(&decl.name))?;
    spec.build(&points)
        .ok_or_else(|| msg::point_projection(&decl.name))
}

pub(super) fn project_region(
    scene: &Scene,
    frame: Frame,
    order: usize,
) -> Result<kurbo::BezPath, String> {
    let name = &scene.decls[order].name;
    let region = scene
        .region_geometry(name)
        .ok_or_else(|| msg::region_undefined(name))?;
    let mut path = kurbo::BezPath::new();
    for ring in region.components.iter().flatten() {
        for (i, &point) in ring.iter().enumerate() {
            let p = frame.project(point);
            if !p.0.is_finite() || !p.1.is_finite() {
                return Err(msg::point_projection(name));
            }
            if i == 0 {
                path.move_to(p)
            } else {
                path.line_to(p)
            }
        }
        path.close_path();
    }
    Ok(path)
}

pub(super) fn project_mark(
    scene: &Scene,
    frame: Frame,
    order: usize,
    shape: Shape,
    end_insets: [f64; 2],
    unbounded: bool,
) -> Result<Option<Graphic>, String> {
    let decl = &scene.decls[order];
    let name = &decl.name;
    let item = &scene.doc.objects[name];
    let color = &item.color;
    let project = |p| frame.project(p);
    let width = item
        .style
        .width
        .unwrap_or_else(|| decl.kind.default_width());
    let fill = || item.style.fill.clone().unwrap_or_else(|| "none".into());
    let pad = (width / 2.).max(2.);
    let head_style = item.style.arrow.unwrap_or(ArrowStyle::End);
    let mut obstacles = Vec::new();
    let mut point = None;
    let edge_box = |pts: &[Point]| {
        let [mut x1, mut y1, mut x2, mut y2] = around(pts[0], pad);
        for &(x, y) in &pts[1..] {
            x1 = x1.min(x - pad);
            y1 = y1.min(y - pad);
            x2 = x2.max(x + pad);
            y2 = y2.max(y + pad);
        }
        [x1, y1, x2, y2]
    };
    let (layer, bounds, body) = match shape {
        Shape::Formula(_) => unreachable!("a formula has only a label"),
        Shape::Scalar(_)
        | Shape::Coordinates(_)
        | Shape::Function
        | Shape::Conic(_)
        | Shape::Implicit
        | Shape::FunctionDefinition => {
            unreachable!("handled by numerical display")
        }
        Shape::Region => {
            use kurbo::{PathSeg, Shape as _};
            let path = project_region(scene, frame, order)?;
            if path.elements().is_empty() {
                return Ok(None);
            }
            let b = path.bounding_box();
            // Label avoidance only; no approximation is used for actual fill,
            // boundary hit testing, or export.
            let stride = (path.elements().len() / 512).max(1);
            for (i, segment) in path.segments().enumerate() {
                if let PathSeg::Line(line) = segment {
                    if i % stride == 0 && line.p0 != line.p1 {
                        obstacles.push(Obstacle::Edge(
                            (line.p0.x, line.p0.y),
                            (line.p1.x, line.p1.y),
                            width / 2.,
                        ));
                    }
                }
            }
            (
                0,
                [b.x0 - pad, b.y0 - pad, b.x1 + pad, b.y1 + pad],
                Paint::Path {
                    path: path.elements().to_vec(),
                    region: true,
                    stroke: color.clone(),
                    width,
                    fill: item.style.fill.clone().unwrap_or_else(|| "#d9e6fb".into()),
                },
            )
        }
        Shape::Path => {
            use kurbo::{ParamCurve, Shape as _};
            let closed = matches!(&decl.kind,crate::Kind::Path{spec,..} if spec.closed);
            let path = project_path(scene, frame, order)?;
            let bbox = path.bounding_box();
            // Label avoidance only: bounded approximate strokes, never used
            // for display, publication, selection or geometry calculations.
            for segment in path.segments() {
                let n = if matches!(segment, kurbo::PathSeg::Line(_)) {
                    1
                } else {
                    8
                };
                let mut a = segment.eval(0.);
                for i in 1..=n {
                    let b = segment.eval(i as f64 / n as f64);
                    if a != b {
                        obstacles.push(Obstacle::Edge((a.x, a.y), (b.x, b.y), width / 2.));
                    }
                    a = b;
                }
            }
            (
                1,
                [bbox.x0 - pad, bbox.y0 - pad, bbox.x1 + pad, bbox.y1 + pad],
                Paint::Path {
                    path: path.elements().to_vec(),
                    region: false,
                    stroke: color.clone(),
                    width,
                    fill: if closed { fill() } else { "none".into() },
                },
            )
        }
        Shape::Angle(..) | Shape::Ticks(..) => {
            let strokes = match shape {
                Shape::Angle(abc, right) => vec![angle(abc.map(project), right)],
                Shape::Ticks(ab, n, parallel) => ticks(ab.map(project), n, parallel),
                _ => unreachable!(),
            };
            for path in &strokes {
                for edge in path.windows(2) {
                    if edge[0] != edge[1] {
                        obstacles.push(Obstacle::Edge(edge[0], edge[1], width / 2.));
                    }
                }
            }
            let points: Vec<_> = strokes.iter().flatten().copied().collect();
            (
                1,
                edge_box(&points),
                Paint::Mark {
                    strokes,
                    stroke: color.clone(),
                    width,
                },
            )
        }
        Shape::Arrow(points) if head_style != ArrowStyle::None => {
            let [a, b] = points.map(project);
            let length = (b.0 - a.0).hypot(b.1 - a.1);
            if !length.is_finite() {
                return Err(msg::point_projection(name));
            }
            if length == 0. {
                return Ok(None);
            }
            obstacles.push(Obstacle::Edge(a, b, width / 2.));
            let head = arrow([a, b], end_insets, head_style, width, &mut obstacles);
            let [start, tip, left, right] = head.vertices;
            let [p, q] = head.tail.unwrap_or([a, b]);
            (
                1,
                edge_box(&[a, b, left, right, p, q]),
                Paint::Arrow {
                    arrow: [
                        start.0, start.1, tip.0, tip.1, left.0, left.1, right.0, right.1,
                    ],
                    tail: head.tail.map(|_| [p.0, p.1, q.0, q.1]),
                    open: head_style == ArrowStyle::Open,
                    stroke: color.clone(),
                    width,
                },
            )
        }
        Shape::Circle(circle) => {
            let (x, y) = project(circle.center);
            let r = circle.radius * frame.scale;
            if !x.is_finite() || !y.is_finite() || !r.is_finite() {
                return Err(msg::circle_projection(name));
            }
            obstacles.push(Obstacle::Ring((x, y), r, width / 2.));
            (
                0,
                around((x, y), r + width / 2.),
                Paint::Circle {
                    circle: [x, y, r],
                    stroke: color.clone(),
                    width,
                    fill: fill(),
                },
            )
        }
        Shape::Line(points) | Shape::Segment(points) | Shape::Arrow(points) => {
            let infinite = matches!(shape, Shape::Line(_));
            let projected = points.map(project);
            let [a, b] = if infinite && !unbounded {
                let Some(line) = clipped(projected, [0., 0., 900., 640.]) else {
                    return Ok(None);
                };
                line
            } else {
                projected
            };
            if a != b {
                if infinite && unbounded {
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let len = dx.hypot(dy);
                    if !len.is_finite() || len == 0. {
                        return Err(msg::point_projection(name));
                    }
                    obstacles.push(Obstacle::Line(a, (dx / len, dy / len), width / 2.));
                } else {
                    obstacles.push(Obstacle::Edge(a, b, width / 2.));
                }
            } else if infinite && unbounded {
                return Err(msg::point_projection(name));
            }
            (
                1,
                edge_box(&[a, b]),
                Paint::Segment {
                    line: [a.0, a.1, b.0, b.1],
                    stroke: color.clone(),
                    width,
                },
            )
        }
        Shape::Triangle(corners) => {
            let [a, b, c] = corners.map(project);
            for (p, q) in [(a, b), (b, c), (c, a)] {
                if p != q {
                    obstacles.push(Obstacle::Edge(p, q, width / 2.));
                }
            }
            (
                1,
                edge_box(&[a, b, c]),
                Paint::Triangle {
                    triangle: [a.0, a.1, b.0, b.1, c.0, c.1],
                    stroke: color.clone(),
                    width,
                    fill: fill(),
                },
            )
        }
        Shape::Point(p) => {
            let handle = Handle::project(decl, frame, p)?;
            let (px, py) = (handle.px, handle.py);
            let radius = item.style.point_radius.unwrap_or(7.5);
            obstacles.push(Obstacle::Dot((px, py), radius * (8. / 7.5)));
            point = Some(handle);
            (
                2,
                around((px, py), radius * 1.2),
                Paint::Circle {
                    circle: [px, py, radius],
                    stroke: "white".into(),
                    width: radius * (2.4 / 7.5),
                    fill: color.clone(),
                },
            )
        }
    };
    if !bounds.iter().all(|x| x.is_finite()) {
        return Err(msg::point_projection(name));
    }
    Ok(Some(Graphic {
        kind: decl.kind.appearance().0,
        id: item.id,
        locked: item.locked,
        order,
        layer,
        bounds,
        placement: None,
        offset: (0., 0.),
        ink: Arc::new(Ink {
            name: name.clone(),
            color: color.clone(),
            style: item.style.clone(),
            body,
            kind: InkKind::Mark {
                shape,
                end_insets,
                point,
                obstacles,
            },
        }),
    }))
}
