//! Retained page primitives shared by the desktop and SVG writer.
use crate::paint::Paint;
use crate::placement::{
    around, label_position, overlaps, search_area, Bounds, Obstacle, Obstacles,
};
use crate::{messages as msg, Frame, Kind, Point, Scene, Shape};
use std::collections::BTreeMap;
use std::sync::Arc;
use typeset::render::{render_engine_svg, EngineSvgOptions};

pub struct Picture {
    pub svg: String,
    pub warnings: Vec<String>,
    pub frame: Frame,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Handle {
    pub name: String,
    pub free: bool,
    pub x: f64,
    pub y: f64,
    pub px: f64,
    pub py: f64,
}

#[derive(Clone)]
pub struct Graphic {
    pub id: u32,
    pub order: usize,
    pub layer: u8,
    pub bounds: Bounds,
    pub offset: Point,
    placement: Option<Placement>,
    ink: Arc<Ink>,
}

#[derive(Clone, Copy, PartialEq)]
struct Placement {
    anchor: Point,
    angle: f64,
    manual: Option<Point>,
}

// The label outline survives position changes. The placement is frame-specific.
struct Ink {
    name: String,
    color: String,
    body: Paint,
    kind: InkKind,
}

enum InkKind {
    Mark {
        shape: Shape,
        point: Option<Handle>,
        obstacles: Vec<Obstacle>,
    },
    Label {
        radius: f64,
        baseline: Point,
        size: Point,
        latex: String,
    },
}

impl Graphic {
    // Label collision avoidance uses a circle. Painting needs only the ink box.
    pub fn paint_bounds(&self) -> Bounds {
        if let InkKind::Label {
            size: (w, h),
            baseline: (x, y),
            ..
        } = self.ink.kind
        {
            let center = (self.offset.0 - x, self.offset.1 - y);
            [
                center.0 - w / 2.,
                center.1 - h / 2.,
                center.0 + w / 2.,
                center.1 + h / 2.,
            ]
        } else {
            self.bounds
        }
    }

    pub fn body(&self) -> &impl serde::Serialize {
        &self.ink.body
    }

    pub fn point(&self) -> Option<&Handle> {
        match &self.ink.kind {
            InkKind::Mark { point, .. } => point.as_ref(),
            InkKind::Label { .. } => None,
        }
    }

    pub fn same_ink(&self, old: &Self) -> bool {
        Arc::ptr_eq(&self.ink, &old.ink)
    }

    pub fn label(&self) -> Option<(&str, Point)> {
        self.placement.map(|p| (self.ink.name.as_str(), p.anchor))
    }

    pub fn unchanged(&self, old: &Self) -> bool {
        self.same_ink(old)
            && self.order == old.order
            && self.offset == old.offset
            && self.label() == old.label()
    }
}

pub struct DisplayList {
    pub nodes: BTreeMap<u64, Graphic>,
    pub frame: Frame,
    pub warnings: Vec<String>,
}

fn project_mark(
    scene: &Scene,
    frame: Frame,
    order: usize,
    shape: Shape,
) -> Result<Graphic, String> {
    let decl = &scene.decls[order];
    let name = &decl.name;
    let item = &scene.doc.objects[name];
    let color = &item.color;
    let project = |p| frame.project(p);
    let mut obstacles = Vec::new();
    let mut point = None;
    let edge_box = |pts: &[Point]| {
        let [mut x1, mut y1, mut x2, mut y2] = around(pts[0], 2.);
        for &(x, y) in &pts[1..] {
            x1 = x1.min(x - 2.);
            y1 = y1.min(y - 2.);
            x2 = x2.max(x + 2.);
            y2 = y2.max(y + 2.);
        }
        [x1, y1, x2, y2]
    };
    let (layer, bounds, body) = match shape {
        Shape::Formula(_) => unreachable!("a formula has only a label"),
        Shape::Arrow(points) => {
            let [a, b] = points.map(project);
            let delta = (b.0 - a.0, b.1 - a.1);
            let length = delta.0.hypot(delta.1);
            if !length.is_finite() {
                return Err(msg::point_projection(name));
            }
            let (dx, dy) = if length > 0. {
                (delta.0 / length, delta.1 / length)
            } else {
                (0., 0.)
            };
            let head = 18_f64.min(length * 0.36);
            let inset = 9_f64.min(length * 0.2);
            let tip = (b.0 - dx * inset, b.1 - dy * inset);
            let base = (tip.0 - head * dx, tip.1 - head * dy);
            let left = (base.0 - head * dy * 0.42, base.1 + head * dx * 0.42);
            let right = (base.0 + head * dy * 0.42, base.1 - head * dx * 0.42);
            if a != b {
                obstacles.push(Obstacle::Edge(a, b));
                obstacles.push(Obstacle::Dot(base, head * 0.42));
            }
            (
                1,
                edge_box(&[a, tip, left, right, b]),
                Paint::Arrow {
                    arrow: [a.0, a.1, tip.0, tip.1, left.0, left.1, right.0, right.1],
                    stroke: color.clone(),
                    width: 3.,
                },
            )
        }
        Shape::Circle(circle) => {
            let (x, y) = project(circle.center);
            let r = circle.radius * frame.scale;
            if !x.is_finite() || !y.is_finite() || !r.is_finite() {
                return Err(msg::circle_projection(name));
            }
            obstacles.push(Obstacle::Ring((x, y), r));
            (
                0,
                around((x, y), r + 1.4),
                Paint::Circle {
                    circle: [x, y, r],
                    stroke: color.clone(),
                    width: 2.8,
                    fill: "none".into(),
                },
            )
        }
        Shape::Segment(points) => {
            let [a, b] = points.map(project);
            if a != b {
                obstacles.push(Obstacle::Edge(a, b));
            }
            (
                1,
                edge_box(&[a, b]),
                Paint::Segment {
                    line: [a.0, a.1, b.0, b.1],
                    stroke: color.clone(),
                    width: 2.5,
                },
            )
        }
        Shape::Triangle(corners) => {
            let [a, b, c] = corners.map(project);
            for (p, q) in [(a, b), (b, c), (c, a)] {
                if p != q {
                    obstacles.push(Obstacle::Edge(p, q));
                }
            }
            (
                1,
                edge_box(&[a, b, c]),
                Paint::Triangle {
                    triangle: [a.0, a.1, b.0, b.1, c.0, c.1],
                    stroke: color.clone(),
                    width: 3.2,
                },
            )
        }
        Shape::Point((x, y)) => {
            let (px, py) = project((x, y));
            if !px.is_finite() || !py.is_finite() {
                return Err(msg::point_projection(name));
            }
            obstacles.push(Obstacle::Dot((px, py), 8.));
            point = Some(Handle {
                name: name.clone(),
                free: matches!(decl.kind, crate::Kind::Point(..)),
                x,
                y,
                px,
                py,
            });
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
    Ok(Graphic {
        id: item.id,
        order,
        layer,
        bounds,
        placement: None,
        offset: (0., 0.),
        ink: Arc::new(Ink {
            name: name.clone(),
            color: color.clone(),
            body,
            kind: InkKind::Mark {
                shape,
                point,
                obstacles,
            },
        }),
    })
}

fn typeset(name: &str, item: &crate::Item, latex: &str) -> Result<Arc<Ink>, String> {
    let formula = render_engine_svg(
        latex,
        &EngineSvgOptions {
            font_size_px: 32.,
            color: item.color.clone(),
            id_prefix: Some(format!("point-{}-", item.id)),
            ..Default::default()
        },
    )
    .map_err(msg::formula_layout)?;
    let width = formula.left + formula.right;
    let height = formula.ascent + formula.descent;
    if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
        return Err(msg::empty_formula().into());
    }
    Ok(Arc::new(Ink {
        name: name.into(),
        color: item.color.clone(),
        body: Paint::Label(formula.body),
        kind: InkKind::Label {
            latex: latex.into(),
            radius: width.hypot(height) / 2.,
            size: (width, height),
            baseline: (formula.left - width / 2., formula.ascent - height / 2.),
        },
    }))
}

// Aim outward from an incident edge or triangle, independent of the page center.
fn outward_angles(scene: &Scene) -> BTreeMap<&str, f64> {
    let mut angles = BTreeMap::new();
    for decl in &scene.decls {
        let Some(shape) = scene.shape(&decl.name) else {
            continue;
        };
        let vertices: &[Point] = match &shape {
            Shape::Segment(ab) | Shape::Arrow(ab) => ab,
            Shape::Triangle(abc) => abc,
            _ => continue,
        };
        let n = vertices.len() as f64;
        let x = vertices.iter().map(|p| p.0).sum::<f64>() / n;
        let y = vertices.iter().map(|p| p.1).sum::<f64>() / n;
        for (name, p) in decl.kind.references().iter().zip(vertices) {
            if *p != (x, y) {
                angles
                    .entry(name.as_str())
                    .or_insert_with(|| (y - p.1).atan2(p.0 - x));
            }
        }
    }
    angles
}

fn label_angle(scene: &Scene, decl: &crate::Declaration, outward: &BTreeMap<&str, f64>) -> f64 {
    let kind = &decl.kind;
    let line = match kind {
        Kind::Midpoint([a, b]) => match (scene.shape(a), scene.shape(b)) {
            (Some(Shape::Point(p)), Some(Shape::Point(q))) => Some([p, q]),
            _ => None,
        },
        Kind::Formula { anchor, .. } => match scene.shape(anchor) {
            Some(Shape::Arrow(ab) | Shape::Segment(ab)) => Some(ab),
            _ => None,
        },
        _ => None,
    };
    if let Some([a, b]) = line {
        (a.0 - b.0).atan2(a.1 - b.1)
    } else {
        outward
            .get(decl.name.as_str())
            .copied()
            .unwrap_or(-std::f64::consts::FRAC_PI_4)
    }
}

impl DisplayList {
    pub fn build(scene: &Scene, previous: Option<&Self>) -> Result<Self, String> {
        let frame = scene.frame();
        frame.validate()?;
        let previous = previous.filter(|old| old.frame == frame);
        let prior = |key: &u64| previous.and_then(|list| list.nodes.get(key));
        let mut nodes = BTreeMap::new();
        let mut obstacles = Obstacles::new();
        let outward = outward_angles(scene);
        let mut labels = Vec::new();
        let mut dirty = Vec::new();
        for (order, decl) in scene.decls.iter().enumerate() {
            let name = &decl.name;
            let Some(shape) = scene.shape(name) else {
                continue;
            };
            let item = &scene.doc.objects[name];
            // The low bit distinguishes a label from its owner's mark.
            let key = u64::from(item.id) * 2;
            if let Shape::Point(p) | Shape::Formula(p) = shape {
                let anchor = frame.project(p);
                let placement = Placement {
                    anchor,
                    angle: label_angle(scene, decl, &outward),
                    manual: item.offset,
                };
                labels.push((key + 1, order, placement));
                if matches!(shape, Shape::Formula(_)) {
                    continue;
                }
            }
            let cached = prior(&key).filter(|node| {
                node.ink.name == *name
                    && node.ink.color == item.color
                    && matches!(node.ink.kind,InkKind::Mark{shape:old,..} if shape==old)
            });
            let mark = if let Some(old) = cached {
                Graphic {
                    order,
                    ..old.clone()
                }
            } else {
                let mark = project_mark(scene, frame, order, shape)?;
                dirty.push(mark.bounds);
                if let Some(old) = prior(&key) {
                    dirty.push(old.bounds);
                }
                mark
            };
            if let InkKind::Mark {
                obstacles: items, ..
            } = &mark.ink.kind
            {
                for &item in items {
                    obstacles.insert(item, mark.bounds);
                }
            }
            nodes.insert(key, mark);
        }

        // Reserve manual positions before placing any automatic label. Keep
        // declaration order within each group, independent of the previous frame.
        labels.sort_by_key(|(_, _, p)| p.manual.is_none());
        let mut reflow = previous.is_none();
        if let Some(old) = previous {
            let mut count = 0;
            for (key, node) in &old.nodes {
                if node.placement.is_some() {
                    count += 1;
                } else if !nodes.contains_key(key) {
                    dirty.push(node.bounds);
                }
            }
            reflow = count != labels.len()
                || labels.iter().any(|(key, order, p)| {
                    prior(key).is_none_or(|old| {
                        old.order != *order
                            || old
                                .placement
                                .is_none_or(|q| q.manual.is_some() != p.manual.is_some())
                    })
                });
        }
        for (key, order, placement) in labels {
            let decl = &scene.decls[order];
            let item = &scene.doc.objects[&decl.name];
            let previous_label = prior(&key);
            let text = match &decl.kind {
                Kind::Formula { latex, .. } => std::borrow::Cow::Borrowed(latex.as_str()),
                _ => decl.name.replace('_', r"\_").into(),
            };
            let ink = match previous_label {
                Some(label)
                    if label.ink.name == decl.name
                        && label.ink.color == item.color
                        && matches!(&label.ink.kind, InkKind::Label {latex,..} if *latex==text) =>
                {
                    label.ink.clone()
                }
                _ => typeset(&decl.name, item, &text).map_err(|e| msg::line(decl.line, e))?,
            };
            let InkKind::Label {
                radius, baseline, ..
            } = ink.kind
            else {
                unreachable!("label key")
            };
            let anchor = placement.anchor;
            let search = search_area(anchor, radius);
            let cached = previous_label.filter(|old| {
                !reflow
                    && Arc::ptr_eq(&old.ink, &ink)
                    && old.placement == Some(placement)
                    && (placement.manual.is_some() || !dirty.iter().any(|&b| overlaps(search, b)))
            });
            let label = if let Some(old) = cached {
                old.clone()
            } else {
                let center = match placement.manual {
                    Some((dx, dy)) => (anchor.0 + dx, anchor.1 + dy),
                    None => label_position(anchor, radius, placement.angle, &obstacles),
                };
                let bounds = around(center, radius);
                if previous_label.is_none_or(|old| old.bounds != bounds) {
                    if let Some(old) = previous_label {
                        dirty.push(old.bounds);
                    }
                    dirty.push(bounds);
                }
                Graphic {
                    id: item.id,
                    layer: 3,
                    order,
                    bounds,
                    placement: Some(placement),
                    offset: (center.0 + baseline.0, center.1 + baseline.1),
                    ink,
                }
            };
            obstacles.insert(
                Obstacle::Dot(
                    (label.offset.0 - baseline.0, label.offset.1 - baseline.1),
                    radius,
                ),
                label.bounds,
            );
            nodes.insert(key, label);
        }
        Ok(Self {
            frame,
            nodes,
            warnings: scene.geometry.warnings(),
        })
    }

    pub fn svg(&self) -> String {
        let mut svg = String::from(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="900" height="640" viewBox="0 0 900 640"><rect width="900" height="640" fill="white"/>"#,
        );
        let mut ordered: Vec<_> = self.nodes.values().collect();
        ordered.sort_unstable_by_key(|n| (n.layer, n.order));
        for node in ordered {
            node.ink.body.write_svg(&mut svg, node.offset);
        }
        svg.push_str("</svg>");
        svg
    }
}

pub fn render(scene: &Scene) -> Result<Picture, String> {
    let list = DisplayList::build(scene, None)?;
    Ok(Picture {
        svg: list.svg(),
        warnings: list.warnings,
        frame: list.frame,
    })
}
