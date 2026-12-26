//! Retained page primitives shared by the desktop and SVG writer.
use crate::paint::Paint;
use crate::placement::{
    around, label_position, overlaps, search_area, Bounds, Obstacle, Obstacles,
};
use crate::{messages as msg, Frame, Point, Scene, Shape};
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
    ink: Arc<Ink>,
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

    pub fn unchanged(&self, old: &Self) -> bool {
        self.same_ink(old) && self.order == old.order && self.offset == old.offset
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

fn typeset(mark: &Graphic) -> Result<Arc<Ink>, String> {
    let name = &mark.ink.name;
    let color = &mark.ink.color;
    let formula = render_engine_svg(
        &name.replace('_', r"\_"),
        &EngineSvgOptions {
            font_size_px: 32.,
            color: color.clone(),
            id_prefix: Some(format!("point-{}-", mark.id)),
            ..Default::default()
        },
    )?;
    let width = formula.left + formula.right;
    let height = formula.ascent + formula.descent;
    Ok(Arc::new(Ink {
        name: name.clone(),
        color: color.clone(),
        body: Paint::Label(formula.body),
        kind: InkKind::Label {
            radius: width.hypot(height) / 2.,
            size: (width, height),
            baseline: (formula.left - width / 2., formula.ascent - height / 2.),
        },
    }))
}

impl DisplayList {
    pub fn build(scene: &Scene, previous: Option<&Self>) -> Result<Self, String> {
        let frame = scene.frame();
        frame.validate()?;
        let previous = previous.filter(|old| old.frame == frame);
        let prior = |key: &u64| previous.and_then(|list| list.nodes.get(key));
        let mut nodes = BTreeMap::new();
        let mut obstacles = Obstacles::new();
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
                obstacles: items,
                point,
                ..
            } = &mark.ink.kind
            {
                for &item in items {
                    obstacles.insert(item, mark.bounds);
                }
                if point.is_some() {
                    labels.push(key);
                }
            }
            nodes.insert(key, mark);
        }

        // Layout is greedy in declaration order. An earlier label can affect later ones.
        let mut reflow = previous.is_none();
        if let Some(old) = previous {
            for (key, node) in &old.nodes {
                if node.layer == 3 {
                    if nodes
                        .get(&(key - 1))
                        .is_none_or(|mark| mark.order != node.order)
                    {
                        reflow = true;
                    }
                } else if !nodes.contains_key(key) {
                    dirty.push(node.bounds);
                }
            }
        }
        for key in labels {
            let mark = &nodes[&key];
            let p = mark.point().expect("point label");
            let previous_label = prior(&(key + 1));
            let ink = match previous_label {
                Some(label) if label.ink.name == p.name && label.ink.color == mark.ink.color => {
                    label.ink.clone()
                }
                _ => typeset(mark)?,
            };
            let InkKind::Label {
                radius, baseline, ..
            } = ink.kind
            else {
                unreachable!("label key")
            };
            let search = search_area((p.px, p.py), radius);
            let cached = previous_label.filter(|old| {
                !reflow
                    && Arc::ptr_eq(&old.ink, &ink)
                    && prior(&key).is_some_and(|m| m.same_ink(mark))
                    && !dirty.iter().any(|&b| overlaps(search, b))
            });
            let label = if let Some(old) = cached {
                old.clone()
            } else {
                let center = label_position((p.px, p.py), radius, &obstacles);
                let bounds = around(center, radius);
                if previous_label.is_none_or(|old| old.bounds != bounds) {
                    if let Some(old) = previous_label {
                        dirty.push(old.bounds);
                    }
                    dirty.push(bounds);
                }
                Graphic {
                    id: mark.id,
                    layer: 3,
                    order: mark.order,
                    bounds,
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
            nodes.insert(key + 1, label);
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
