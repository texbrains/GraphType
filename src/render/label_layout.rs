//! Typesetting cache, label anchors and deterministic obstacle-aware reflow.
use super::{chart, DisplayList, Graphic, Ink, InkKind};
use crate::{
    labels::{Content, Label},
    messages as msg,
    paint::Paint,
    placement::{
        around, label_position_with_hint, overlaps, search_area, Bounds, Obstacle, Obstacles,
    },
    Frame, Kind, Point, Quantity, Scene, Shape,
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Placement {
    pub(super) anchor: Point,
    pub(super) angle: f64,
    pub(super) manual: Option<Point>,
    pub(super) measurement: Option<Quantity>,
}

impl Placement {
    pub(super) fn for_label(
        scene: &Scene,
        decl: &crate::Declaration,
        frame: Frame,
        point: Point,
        outward: &BTreeMap<&str, f64>,
        unbounded: bool,
    ) -> Result<Self, String> {
        let mut placement = Self {
            anchor: frame.project(point),
            angle: label_angle(scene, decl, outward),
            manual: scene.doc.objects[&decl.name].offset,
            measurement: None,
        };
        if let Kind::Measure(target) = &decl.kind {
            placement.measurement = scene.quantity(decl);
            // Fit deliberately crops oversized circumcircles. Anchor to the near
            // arc when the usual rightmost point is outside the sheet.
            if let Some(Shape::Circle(c)) = scene.shape(target).filter(|_| !unbounded) {
                let (x, y) = placement.anchor;
                if !(0.0..=900.).contains(&x) || !(0.0..=640.).contains(&y) {
                    let (cx, cy) = frame.project(c.center);
                    let angle = (320. - cy).atan2(450. - cx);
                    let r = c.radius * frame.scale;
                    placement.anchor = (cx + r * angle.cos(), cy + r * angle.sin());
                    placement.angle = angle;
                }
            }
        }
        if !placement.anchor.0.is_finite() || !placement.anchor.1.is_finite() {
            return Err(msg::point_projection(&decl.name));
        }
        Ok(placement)
    }

    fn position(
        self,
        radius: f64,
        block: Option<Point>,
        obstacles: &Obstacles,
        hint: Option<Point>,
    ) -> Point {
        let (x, y) = self.anchor;
        if let Some((dx, dy)) = self.manual {
            return (x + dx, y + dy);
        }
        // Prefer the centroid for area, the normal for length and the inside
        // of an angle beyond its arc. Fall back to the regular obstacle search.
        if let (Some(quantity), Some((w, h))) = (self.measurement, block) {
            let (sin, cos) = self.angle.sin_cos();
            let extent = w * cos.abs() + h * sin.abs();
            let distances: &[f64] = match quantity {
                Quantity::Area => &[0.],
                Quantity::Angle => &[extent + 42., extent + 58.],
                Quantity::Length => &[extent + 12., extent + 22.],
                _ => &[],
            };
            for distance in distances {
                let center = (x + cos * distance, y + sin * distance);
                if obstacles.fits(center, (w, h)) {
                    return center;
                }
            }
        }
        label_position_with_hint(self.anchor, radius, block, self.angle, obstacles, hint)
    }
}

pub(super) fn typeset(
    name: &str,
    item: &crate::Item,
    content: Content,
    prior: Option<&Graphic>,
    font: crate::MathFont,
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
    let label = Label::new(content, item.color.clone(), font)?;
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
pub(super) fn outward_angles(scene: &Scene) -> BTreeMap<&str, f64> {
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
        Kind::Formula { anchor, .. } | Kind::Text { anchor, .. } | Kind::Measure(anchor) => {
            match scene.shape(anchor) {
                Some(Shape::Arrow(ab) | Shape::Segment(ab)) => Some(ab),
                Some(Shape::Circle(_)) => return 0.,
                Some(Shape::Angle(corners, _)) => {
                    let [a, b] = crate::geometry::Angle::new(corners)
                        .expect("constructed angle")
                        .bisector();
                    return (a.1 - b.1).atan2(b.0 - a.0);
                }
                Some(Shape::Point(_)) if matches!(kind, Kind::Measure(_)) => {
                    return outward
                        .get(anchor.as_str())
                        .copied()
                        .unwrap_or(-std::f64::consts::FRAC_PI_4);
                }
                _ => None,
            }
        }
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

pub(super) fn place(
    scene: &Scene,
    previous: Option<&DisplayList>,
    unbounded: bool,
    mut labels: Vec<(u64, usize, Placement)>,
    nodes: &mut BTreeMap<u64, Graphic>,
    obstacles: &mut Obstacles,
    dirty: &mut Vec<Bounds>,
) -> Result<(), String> {
    let prior = |key: &u64| previous.and_then(|list| list.nodes.get(key));
    let labels_total = crate::profile::span("rust_labels_total");
    let reflow_span = crate::profile::span("rust_label_reflow");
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
                dirty.push(node.invalidation_bounds(unbounded));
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
    drop(reflow_span);
    for (key, order, placement) in labels {
        let decl = &scene.decls[order];
        let item = &scene.doc.objects[&decl.name];
        let previous_label = prior(&key);
        let size = item
            .style
            .font_size
            .or_else(|| decl.kind.default_font_size())
            .expect("label font");
        let typeset_span = crate::profile::span("rust_label_typeset");
        let content = Content::of(scene, decl, size)
            .map_err(|e| msg::line(decl.line, msg::label_error(&decl.name, e)))?;
        let ink = typeset(
            &decl.name,
            item,
            content,
            previous_label,
            scene.doc.math_font,
        )
        .map_err(|e| msg::line(decl.line, msg::label_error(&decl.name, e)))?;
        drop(typeset_span);
        let InkKind::Label {
            radius,
            baseline,
            size,
        } = ink.kind
        else {
            unreachable!("label key")
        };
        let block = matches!(decl.kind, Kind::Text { .. } | Kind::Measure(_))
            .then_some((size.0 / 2., size.1 / 2.));
        let anchor = placement.anchor;
        let search = search_area(anchor, radius);
        let dirty_span = crate::profile::span("rust_label_dirty_check");
        let cached = previous_label.filter(|old| {
            !reflow
                && Arc::ptr_eq(&old.ink, &ink)
                && old.placement == Some(placement)
                && (placement.manual.is_some() || !dirty.iter().any(|&b| overlaps(search, b)))
        });
        drop(dirty_span);
        let label = if let Some(old) = cached {
            Graphic {
                locked: item.locked,
                ..old.clone()
            }
        } else {
            let hint = previous_label.and_then(|old| {
                let previous = old.placement?;
                if previous.manual.is_some() {
                    return None;
                }
                let [l, t, r, b] = old.bounds;
                Some((
                    anchor.0 + l.midpoint(r) - previous.anchor.0,
                    anchor.1 + t.midpoint(b) - previous.anchor.1,
                ))
            });
            let placement_span = crate::profile::span("rust_label_placement");
            let center = placement.position(radius, block, obstacles, hint);
            drop(placement_span);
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
    drop(labels_total);
    Ok(())
}
