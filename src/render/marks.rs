//! Build clipped lines, annotation strokes and arrowheads in paper coordinates.
use super::{Graphic, Handle, Ink, InkKind};
use crate::paint::Paint;
use crate::placement::{around, Obstacle};
use crate::{messages as msg, Scene, Shape};
use crate::{ArrowStyle, Frame, Point};
use std::sync::Arc;

/// Intersect the infinite line with the page, independent of its defining points' distance.
fn clipped(frame: Frame, [a, b]: [Point; 2]) -> Option<[Point; 2]> {
    let (x, y) = frame.project(a);
    let (dx, dy) = (b.0 - a.0, a.1 - b.1);
    let span = dx.abs().max(dy.abs());
    let (dx, dy) = (dx / span, dy / span);
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for (origin, delta, limit) in [(x, dx, 900.), (y, dy, 640.)] {
        if delta == 0. {
            if !(0.0..=limit).contains(&origin) {
                return None;
            }
        } else {
            let (p, q) = (-origin / delta, (limit - origin) / delta);
            lo = lo.max(p.min(q));
            hi = hi.min(p.max(q));
        }
    }
    (lo < hi).then(|| {
        [lo, hi].map(|t| {
            (
                dx.mul_add(t, x).clamp(0., 900.),
                dy.mul_add(t, y).clamp(0., 640.),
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
    mut visible: [bool; 2],
    style: ArrowStyle,
    width: f64,
    obstacles: &mut Vec<Obstacle>,
) -> Arrow {
    if style == ArrowStyle::Start {
        points.reverse();
        visible.reverse();
    }
    let [a, b] = points;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy);
    let (u, v) = (dx / length, dy / length);
    let both = style == ArrowStyle::Both;
    let inset = 9_f64.min(length * 0.2);
    let start = if both && visible[0] { inset } else { 0. };
    let end = if visible[1] { inset } else { 0. };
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

pub(super) fn project_mark(
    scene: &Scene,
    frame: Frame,
    order: usize,
    shape: Shape,
    visible: [bool; 2],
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
            let head = arrow([a, b], visible, head_style, width, &mut obstacles);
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
            let [a, b] = if matches!(shape, Shape::Line(_)) {
                let Some(line) = clipped(frame, points) else {
                    return Ok(None);
                };
                line
            } else {
                points.map(project)
            };
            if a != b {
                obstacles.push(Obstacle::Edge(a, b, width / 2.));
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
            obstacles.push(Obstacle::Dot((px, py), 8.));
            point = Some(handle);
            (
                2,
                around((px, py), 9.),
                Paint::Circle {
                    circle: [px, py, 7.5],
                    stroke: "white".into(),
                    width: 2.4,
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
                visible,
                point,
                obstacles,
            },
        }),
    }))
}
