//! Retained page primitives shared by the desktop and SVG writer.
mod chart;
mod marks;
use crate::labels::{Content, Label};
use crate::paint::Paint;
use crate::placement::{
    around, label_position, overlaps, search_area, Bounds, Obstacle, Obstacles,
};
use crate::publication::{self, Format};
use crate::{messages as msg, Frame, Kind, Point, Scene, Shape, Style};
use std::collections::BTreeMap;
use std::sync::Arc;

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

impl Handle {
    fn project(decl: &crate::Declaration, frame: Frame, (x, y): Point) -> Result<Self, String> {
        let (px, py) = frame.project((x, y));
        if !px.is_finite() || !py.is_finite() {
            return Err(msg::point_projection(&decl.name));
        }
        Ok(Self {
            name: decl.name.clone(),
            free: matches!(decl.kind, Kind::Point(..)),
            x,
            y,
            px,
            py,
        })
    }
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct HiddenPoint {
    pub id: u32,
    pub locked: bool,
    #[serde(flatten)]
    pub point: Handle,
}

#[derive(Clone)]
pub struct Graphic {
    pub kind: &'static str,
    pub id: u32,
    pub locked: bool,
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
    style: Style,
    body: Paint,
    kind: InkKind,
}

enum InkKind {
    Chart,
    Mark {
        shape: Shape,
        visible: [bool; 2],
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
    pub fn name(&self) -> &str {
        &self.ink.name
    }

    pub fn opacity(&self) -> f64 {
        self.ink.style.opacity.unwrap_or(1.)
    }

    pub fn dash_pattern(&self) -> Option<Vec<f64>> {
        self.ink
            .style
            .dash
            .map(|dash| dash.pattern(self.ink.body.width()))
            .filter(|p| !p.is_empty())
    }

    // The search can cover a larger area than the painted ink.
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
            InkKind::Label { .. } | InkKind::Chart => None,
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
            && self.locked == old.locked
            && self.offset == old.offset
            && self.label() == old.label()
    }
}

pub struct DisplayList {
    pub nodes: BTreeMap<u64, Graphic>,
    /// Only for manipulating inputs of a selected object. Never painted into the page.
    pub hidden_points: Vec<HiddenPoint>,
    pub frame: Frame,
    pub warnings: Vec<String>,
}

fn typeset(
    name: &str,
    item: &crate::Item,
    content: Content,
    prior: Option<&Graphic>,
) -> Result<Arc<Ink>, String> {
    if let Some(label) = prior {
        if label.ink.name == name
            && label.ink.color == item.color
            && label.ink.style == item.style
            && matches!(&label.ink.body,Paint::Label(old) if old.content == content)
        {
            return Ok(label.ink.clone());
        }
    }
    let label = Label::new(content, item.color.clone())?;
    let [l, t, r, b] = label.bounds();
    let (width, height) = (r - l, b - t);
    if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
        return Err(msg::empty_formula().into());
    }
    Ok(Arc::new(Ink {
        name: name.into(),
        color: item.color.clone(),
        style: item.style.clone(),
        body: Paint::Label(label),
        kind: InkKind::Label {
            radius: width.hypot(height) / 2.,
            size: (width, height),
            baseline: (-(l + r) / 2., -(t + b) / 2.),
        },
    }))
}

// Aim outward from an incident edge or triangle, independent of the page center.
fn outward_angles(scene: &Scene) -> BTreeMap<&str, f64> {
    let mut angles = BTreeMap::new();
    for decl in &scene.decls {
        if scene.doc.objects[&decl.name].hidden {
            continue;
        }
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
        Kind::Formula { anchor, .. } | Kind::Text { anchor, .. } => match scene.shape(anchor) {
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
        let mut hidden_points = Vec::new();
        let mut obstacles = Obstacles::new();
        let outward = outward_angles(scene);
        let mut labels = Vec::new();
        let mut charts = Vec::new();
        let mut dirty = Vec::new();
        for (order, decl) in scene.decls.iter().enumerate() {
            let name = &decl.name;
            let Some(shape) = scene.shape(name) else {
                continue;
            };
            let item = &scene.doc.objects[name];
            if item.hidden {
                if let Shape::Point(p) = shape {
                    hidden_points.push(HiddenPoint {
                        id: item.id,
                        locked: item.locked,
                        point: Handle::project(decl, frame, p)?,
                    });
                }
                continue;
            }
            if matches!(decl.kind, Kind::Axis { .. } | Kind::Legend { .. }) {
                charts.push((order, shape));
                continue;
            }
            // The low bit distinguishes a label from its owner's mark.
            let key = u64::from(item.id) * 2;
            if let Shape::Point(p) | Shape::Formula(p) = shape {
                let anchor = frame.project(p);
                let placement = Placement {
                    anchor,
                    angle: label_angle(scene, decl, &outward),
                    manual: item.offset,
                };
                if !item.label_hidden {
                    labels.push((key + 1, order, placement));
                }
                if matches!(shape, Shape::Formula(_)) {
                    continue;
                }
            }
            // An arrow meets a visible endpoint's rim, or the exact hidden coordinate.
            let visible = match &decl.kind {
                Kind::Arrow(ab) => ab.each_ref().map(|p| !scene.doc.objects[p].hidden),
                _ => [false; 2],
            };
            let cached = prior(&key).filter(|node| {
                node.ink.name == *name
                    && node.ink.color == item.color
                    && node.ink.style == item.style
                    && matches!(node.ink.kind, InkKind::Mark {shape:old,visible:prior,..}
                        if shape == old && prior == visible)
            });
            let mark = if let Some(old) = cached {
                Graphic {
                    order,
                    locked: item.locked,
                    ..old.clone()
                }
            } else {
                let Some(mark) = marks::project_mark(scene, frame, order, shape, visible)? else {
                    continue;
                };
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

        // Reserve the axes and manual legends first. A legend occupies one
        // rectangle even though each swatch and text row retains its own key.
        charts.sort_by_key(|&(order, _)| {
            let decl = &scene.decls[order];
            match decl.kind {
                Kind::Axis { .. } => 0,
                _ if scene.doc.objects[&decl.name].offset.is_some() => 1,
                _ => 2,
            }
        });
        for (order, shape) in charts {
            let decl = &scene.decls[order];
            let chart = chart::draw(scene, order, shape, frame, previous, &mut obstacles)
                .map_err(|e| msg::line(decl.line, msg::label_error(&decl.name, e)))?;
            for (key, part) in chart {
                if prior(&key).is_none_or(|old| !part.unchanged(old)) {
                    dirty.push(part.bounds);
                    if let Some(old) = prior(&key) {
                        dirty.push(old.bounds);
                    }
                }
                nodes.insert(key, part);
            }
        }

        // Reserve manual positions before placing any automatic label. Keep
        // declaration order within each group, independent of the previous frame.
        labels.sort_by_key(|(_, _, p)| p.manual.is_none());
        let mut reflow = previous.is_none();
        if let Some(old) = previous {
            let mut count = 0;
            for (key, node) in &old.nodes {
                if node.placement.is_some() && *key < chart::FIRST_KEY {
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
            let size = item
                .style
                .font_size
                .or_else(|| decl.kind.default_font_size())
                .expect("label font");
            let content = Content::of(&decl.name, &decl.kind, size);
            let ink = typeset(&decl.name, item, content, previous_label)
                .map_err(|e| msg::line(decl.line, msg::label_error(&decl.name, e)))?;
            let InkKind::Label {
                radius,
                baseline,
                size,
            } = ink.kind
            else {
                unreachable!("label key")
            };
            let block =
                matches!(decl.kind, Kind::Text { .. }).then_some((size.0 / 2., size.1 / 2.));
            let anchor = placement.anchor;
            let search = search_area(anchor, radius);
            let cached = previous_label.filter(|old| {
                !reflow
                    && Arc::ptr_eq(&old.ink, &ink)
                    && old.placement == Some(placement)
                    && (placement.manual.is_some() || !dirty.iter().any(|&b| overlaps(search, b)))
            });
            let label = if let Some(old) = cached {
                Graphic {
                    locked: item.locked,
                    ..old.clone()
                }
            } else {
                let center = match placement.manual {
                    Some((dx, dy)) => (anchor.0 + dx, anchor.1 + dy),
                    None => label_position(anchor, radius, block, placement.angle, &obstacles),
                };
                let bounds = match block {
                    Some((w, h)) => [center.0 - w, center.1 - h, center.0 + w, center.1 + h],
                    None => around(center, radius),
                };
                if previous_label.is_none_or(|old| old.bounds != bounds) {
                    if let Some(old) = previous_label {
                        dirty.push(old.bounds);
                    }
                    dirty.push(bounds);
                }
                Graphic {
                    id: item.id,
                    kind: decl.kind.appearance().0,
                    locked: item.locked,
                    layer: 3,
                    order,
                    bounds,
                    placement: Some(placement),
                    offset: (center.0 + baseline.0, center.1 + baseline.1),
                    ink,
                }
            };
            let center = (label.offset.0 - baseline.0, label.offset.1 - baseline.1);
            let obstacle = match block {
                Some(half) => Obstacle::Block(center, half),
                None => Obstacle::Dot(center, radius),
            };
            obstacles.insert(obstacle, label.bounds);
            nodes.insert(key, label);
        }
        Ok(Self {
            frame,
            nodes,
            hidden_points,
            warnings: scene.geometry.warnings(),
        })
    }

    fn ordered(&self) -> impl Iterator<Item = (&Paint, Point, &Style)> {
        let mut ordered: Vec<_> = self.nodes.values().collect();
        ordered.sort_by_key(|n| (n.layer, n.order));
        ordered
            .into_iter()
            .map(|n| (&n.ink.body, n.offset, &n.ink.style))
    }

    pub fn pdf(&self) -> Result<Vec<u8>, String> {
        crate::vector::pdf(self.ordered())
    }

    pub fn emf(&self) -> Result<Vec<u8>, String> {
        crate::vector::emf(self.ordered())
    }

    pub fn export(&self, format: Format) -> Result<String, String> {
        let parts = self.ordered();
        match format {
            Format::Tikz => crate::tikz::write(parts),
            _ => publication::svg(parts, format),
        }
    }
    pub fn svg(&self) -> String {
        self.export(Format::Svg)
            .expect("outlined SVG uses only resolved paths")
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
