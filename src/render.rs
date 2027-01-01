//! Retained page primitives shared by the desktop and SVG writer.
mod chart;
mod marks;
mod plots;
use crate::labels::{Content, Label};
use crate::paint::Paint;
use crate::placement::{
    around, label_position, label_position_with_hint, overlaps, search_area, Bounds, Obstacle,
    Obstacles,
};
use crate::publication::{self, Format};
use crate::{messages as msg, Frame, Kind, Point, Quantity, Scene, Shape, Style};
use std::collections::BTreeMap;
use std::sync::Arc;

pub struct Picture {
    pub svg: String,
    pub warnings: Vec<String>,
    pub frame: Frame,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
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

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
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
    measurement: Option<Quantity>,
}

impl Placement {
    fn for_label(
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
        end_insets: [f64; 2],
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

    pub fn fill_opacity(&self) -> f64 {
        self.ink.style.fill_opacity.unwrap_or(1.)
    }

    pub fn stroke_opacity(&self) -> f64 {
        self.ink.style.stroke_opacity.unwrap_or(1.)
    }

    pub(crate) fn visible_ink(&self) -> bool {
        if self.opacity() == 0. {
            return false;
        }
        if self.layer == 3 || self.stroke_opacity() > 0. {
            return true;
        }
        self.fill_opacity() > 0.
            && matches!(&self.ink.body, Paint::Circle {fill, ..} | Paint::Triangle {fill, ..} if fill != "none")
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

    /// This mark is an unbounded mathematical line, not a segment.
    pub fn is_infinite_line(&self) -> bool {
        matches!(
            self.ink.kind,
            InkKind::Mark {
                shape: Shape::Line(_),
                ..
            }
        )
    }

    fn invalidation_bounds(&self, unbounded: bool) -> Bounds {
        if unbounded && self.is_infinite_line() {
            [
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::INFINITY,
            ]
        } else {
            self.bounds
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

#[derive(Clone)]
pub struct DisplayList {
    pub nodes: BTreeMap<u64, Graphic>,
    /// Only for manipulating inputs of a selected object. Never painted into the page.
    pub hidden_points: Vec<HiddenPoint>,
    pub frame: Frame,
    pub warnings: Vec<String>,
    pub publication_error: Option<String>,
    pub plot_diagnostics: Vec<(u32, usize, &'static str)>,
    plot_cache: BTreeMap<u32, plots::CachedPlot>,
    quality: f64,
    unbounded: bool,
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

// Only unresolved intervals with material projected width are publication
// blockers. A subpixel gap at an isolated piecewise boundary remains a warning.
fn plot_issue(
    name: &str,
    cache: &plots::CachedPlot,
    visible: bool,
) -> Option<(&'static str, String, bool)> {
    let samples = &cache.samples;
    if samples.exhausted {
        Some(("plot_budget", msg::plot_budget(name), true))
    } else if !cache.has_domain() {
        Some(("plot_outside_domain", msg::plot_outside_domain(name), false))
    } else if !samples.defined {
        Some(("plot_undefined", msg::plot_undefined(name), true))
    } else if samples.uncertain {
        Some((
            "plot_unresolved",
            msg::plot_unresolved(name),
            !visible || samples.uncertain_width > 1.,
        ))
    } else if !visible {
        Some(("plot_empty", msg::plot_empty(name), false))
    } else {
        None
    }
}

impl DisplayList {
    pub fn build(scene: &Scene, previous: Option<&Self>) -> Result<Self, String> {
        Self::build_mode(scene, previous, false)
    }

    pub fn build_workspace(scene: &Scene, previous: Option<&Self>) -> Result<Self, String> {
        Self::build_mode(scene, previous, true)
    }

    fn build_mode(scene: &Scene, previous: Option<&Self>, unbounded: bool) -> Result<Self, String> {
        let _display = crate::profile::span("rust_display_list");
        let geometry = crate::profile::span("rust_geometry_ink");
        let frame = scene.frame();
        frame.validate()?;
        let previous = previous
            .filter(|old| old.frame == frame && old.unbounded == unbounded && old.quality == 1.);
        let prior = |key: &u64| previous.and_then(|list| list.nodes.get(key));
        let mut nodes = BTreeMap::new();
        let mut hidden_points = Vec::new();
        let mut obstacles = Obstacles::new();
        obstacles.unbounded = unbounded;
        let outward = outward_angles(scene);
        let mut labels = Vec::new();
        let mut charts = Vec::new();
        let mut functions = Vec::new();
        let mut plot_cache = BTreeMap::new();
        let mut plot_diagnostics = Vec::new();
        let mut plot_warnings = Vec::new();
        let mut undefined = Vec::new();
        let mut dirty = Vec::new();
        for (order, decl) in scene.decls.iter().enumerate() {
            let name = &decl.name;
            let item = &scene.doc.objects[name];
            let Some(shape) = scene.shape(name) else {
                if let Kind::Measure(target) = &decl.kind {
                    if !item.hidden {
                        undefined.push(msg::line(
                            decl.line,
                            msg::undefined_measurement(name, target),
                        ));
                    }
                }
                if !item.hidden {
                    let failure = match decl.kind {
                        Kind::Function { .. } => {
                            Some(("plot_undefined", msg::plot_undefined(name)))
                        }
                        Kind::Coordinates { .. } => {
                            Some(("coordinates_undefined", msg::coordinates_undefined(name)))
                        }
                        _ => None,
                    };
                    if let Some((code, warning)) = failure {
                        plot_diagnostics.push((item.id, decl.line, code));
                        undefined.push(msg::line(decl.line, warning));
                    }
                }
                continue;
            };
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
            if matches!(shape, Shape::Scalar(_)) {
                continue; // Scalars remain editable in Source/Inspector but have no ink.
            }
            if matches!(shape, Shape::Function) {
                functions.push(order);
                continue;
            }
            if matches!(
                decl.kind,
                Kind::Axis { .. } | Kind::Legend { .. } | Kind::Coordinates { .. }
            ) {
                charts.push((order, shape));
                continue;
            }
            // The low bit distinguishes a label from its owner's mark.
            let key = u64::from(item.id) * 2;
            if let Shape::Point(p) | Shape::Formula(p) = shape {
                if !item.label_hidden {
                    let placement =
                        Placement::for_label(scene, decl, frame, p, &outward, unbounded)?;
                    labels.push((key + 1, order, placement));
                }
                if matches!(shape, Shape::Formula(_)) {
                    continue;
                }
            }
            // An arrow meets a visible endpoint's rim, or the exact hidden coordinate.
            let end_insets = match &decl.kind {
                Kind::Arrow(ab) => ab.each_ref().map(|p| {
                    let end = &scene.doc.objects[p];
                    if end.hidden {
                        0.
                    } else {
                        end.style.point_radius.unwrap_or(7.5) * 1.2
                    }
                }),
                _ => [0.; 2],
            };
            let cached = prior(&key).filter(|node| {
                node.ink.name == *name
                    && node.ink.color == item.color
                    && node.ink.style == item.style
                    && matches!(node.ink.kind, InkKind::Mark {shape:old,end_insets:prior,..}
                        if shape == old && prior == end_insets)
            });
            let mark = if let Some(old) = cached {
                Graphic {
                    order,
                    locked: item.locked,
                    ..old.clone()
                }
            } else {
                let Some(mark) =
                    marks::project_mark(scene, frame, order, shape, end_insets, unbounded)?
                else {
                    continue;
                };
                dirty.push(mark.invalidation_bounds(unbounded));
                if let Some(old) = prior(&key) {
                    dirty.push(old.invalidation_bounds(unbounded));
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

        drop(geometry);
        let chart_span = crate::profile::span("rust_charts");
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

        let function_sampling = crate::profile::span("rust_function_sampling");
        let mut budget = crate::plot::SampleBudget::new();
        let mut obstacle_limit = 4096usize;
        for order in functions {
            let decl = &scene.decls[order];
            let item = &scene.doc.objects[&decl.name];
            let key = u64::from(item.id) * 2;
            let (cache, mark) = plots::draw(
                scene,
                order,
                (frame, 1.),
                previous,
                &mut budget,
                &mut obstacles,
                &mut obstacle_limit,
            )?;
            if let Some((code, warning, block)) = plot_issue(&decl.name, &cache, mark.is_some()) {
                plot_diagnostics.push((item.id, decl.line, code));
                let text = msg::line(decl.line, warning);
                if block {
                    undefined.push(text);
                } else {
                    plot_warnings.push(text);
                }
            }
            if let Some(mark) = mark {
                if prior(&key).is_none_or(|old| !mark.unchanged(old)) {
                    dirty.push(mark.bounds);
                    if let Some(old) = prior(&key) {
                        dirty.push(old.bounds);
                    }
                }
                nodes.insert(key, mark);
            }
            plot_cache.insert(item.id, cache);
        }
        drop(function_sampling);

        drop(chart_span);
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
            let content = Content::of(scene, decl, size);
            let ink = typeset(&decl.name, item, content, previous_label)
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
                let center = placement.position(radius, block, &obstacles, hint);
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
        let publication_error =
            (!undefined.is_empty()).then(|| msg::publication_error(undefined.join(" ")));
        let mut warnings = scene.geometry.warnings();
        warnings.extend(undefined);
        warnings.extend(plot_warnings);
        Ok(Self {
            frame,
            nodes,
            hidden_points,
            warnings,
            publication_error,
            plot_diagnostics,
            plot_cache,
            quality: 1.,
            unbounded,
        })
    }

    /// Refine plotted strokes for enlarged vector publication without
    /// changing canonical placement, document geometry or the interactive view.
    /// Finite positive quality is capped at 32; budgets still bound evaluation.
    pub fn publication_quality(&self, scene: &Scene, quality: f64) -> Result<Self, String> {
        if !quality.is_finite() || quality <= 0. {
            return Err(msg::export_region().into());
        }
        let quality = quality.clamp(1., 32.);
        if quality == self.quality || self.plot_cache.is_empty() || self.publication_error.is_some()
        {
            return Ok(self.clone());
        }
        if quality == 1. {
            return Self::build_mode(scene, None, self.unbounded);
        }
        let mut output = self.clone();
        output.quality = quality;
        let mut budget = crate::plot::SampleBudget::new();
        let mut obstacles = Obstacles::new();
        let mut obstacle_limit = 0;
        let mut blocked = Vec::new();
        output.plot_cache.clear();
        output
            .plot_diagnostics
            .retain(|(_, _, code)| !code.starts_with("plot_"));
        for (order, decl) in scene.decls.iter().enumerate() {
            if !matches!(scene.shape(&decl.name), Some(Shape::Function)) {
                continue;
            }
            let item = &scene.doc.objects[&decl.name];
            if item.hidden {
                continue;
            }
            let key = u64::from(item.id) * 2;
            let (cache, mark) = plots::draw(
                scene,
                order,
                (self.frame, quality),
                None,
                &mut budget,
                &mut obstacles,
                &mut obstacle_limit,
            )?;
            if let Some((code, warning, block)) = plot_issue(&decl.name, &cache, mark.is_some()) {
                output.plot_diagnostics.push((item.id, decl.line, code));
                let text = msg::line(decl.line, warning);
                if block {
                    blocked.push(text.clone());
                }
                if !output.warnings.contains(&text) {
                    output.warnings.push(text);
                }
            }
            output.nodes.remove(&key);
            if let Some(mark) = mark {
                output.nodes.insert(key, mark);
            }
            output.plot_cache.insert(item.id, cache);
        }
        if !blocked.is_empty() {
            output.publication_error = Some(msg::publication_error(blocked.join(" ")));
        }
        Ok(output)
    }

    /// Finite visible ink, including annotations, with a modest margin.
    /// Infinite lines are clipped only by the selected export or view region.
    pub fn automatic_region(&self) -> Bounds {
        let mut bounds: Option<Bounds> = None;
        for node in self.nodes.values() {
            if node.is_infinite_line() || !node.visible_ink() {
                continue;
            }
            let [l, t, r, b] = node.paint_bounds();
            bounds = Some(match bounds {
                None => [l, t, r, b],
                Some([a, c, d, e]) => [a.min(l), c.min(t), d.max(r), e.max(b)],
            });
        }
        bounds.map_or([0., 0., 900., 640.], |[l, t, r, b]| {
            let pad = 24.;
            [l - pad, t - pad, r + pad, b + pad]
        })
    }

    fn ordered(&self) -> impl Iterator<Item = (&Paint, Point, &Style)> {
        let mut ordered: Vec<_> = self.nodes.values().collect();
        ordered.sort_by_key(|n| (n.layer, n.order));
        ordered
            .into_iter()
            .map(|n| (&n.ink.body, n.offset, &n.ink.style))
    }

    // Retain the canonical geometry and label positions. Only the
    // publication boundary clips an infinite line to finite endpoints.
    fn region_nodes(&self, region: Bounds) -> Vec<(&Graphic, Option<Paint>)> {
        let mut parts = Vec::new();
        for node in self.nodes.values() {
            let replacement = if let InkKind::Mark {
                shape: Shape::Line(points),
                ..
            } = node.ink.kind
            {
                let width = node.ink.body.width();
                let [l, t, r, b] = region;
                let pad = width / 2. + 1.;
                let Some([a, b]) = marks::clipped(
                    points.map(|p| self.frame.project(p)),
                    [l - pad, t - pad, r + pad, b + pad],
                ) else {
                    continue;
                };
                Some(Paint::Segment {
                    line: [a.0, a.1, b.0, b.1],
                    stroke: node.ink.color.clone(),
                    width,
                })
            } else {
                if !overlaps(node.bounds, region) {
                    continue;
                }
                None
            };
            parts.push((node, replacement));
        }
        parts.sort_by_key(|(node, _)| (node.layer, node.order));
        parts
    }

    fn region_parts<'a>(
        nodes: &'a [(&'a Graphic, Option<Paint>)],
    ) -> impl Iterator<Item = (&'a Paint, Point, &'a Style)> {
        nodes.iter().map(|(node, body)| {
            (
                body.as_ref().unwrap_or(&node.ink.body),
                node.offset,
                &node.ink.style,
            )
        })
    }

    /// Publish a finite rectangle of a workspace list, at its native scale
    /// or an explicitly requested physical width in CSS pixels.
    pub fn export_region(
        &self,
        format: Format,
        bounds: Bounds,
        width: Option<f64>,
    ) -> Result<String, String> {
        self.check_publication()?;
        let sheet = publication::Sheet::new(bounds, width)?;
        let nodes = self.region_nodes(bounds);
        let parts = Self::region_parts(&nodes);
        match format {
            Format::Tikz => crate::tikz::write_in(parts, sheet),
            _ => publication::svg_in(parts, format, sheet),
        }
    }

    pub fn pdf_region(&self, bounds: Bounds, width: Option<f64>) -> Result<Vec<u8>, String> {
        self.check_publication()?;
        let sheet = publication::Sheet::new(bounds, width)?;
        let nodes = self.region_nodes(bounds);
        crate::vector::pdf_in(Self::region_parts(&nodes), sheet)
    }

    pub fn emf_region(&self, bounds: Bounds, width: Option<f64>) -> Result<Vec<u8>, String> {
        self.check_publication()?;
        let sheet = publication::Sheet::new(bounds, width)?;
        let nodes = self.region_nodes(bounds);
        crate::vector::emf_in(Self::region_parts(&nodes), sheet)
    }

    fn check_publication(&self) -> Result<(), String> {
        match &self.publication_error {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }

    pub fn pdf(&self) -> Result<Vec<u8>, String> {
        self.check_publication()?;
        crate::vector::pdf(self.ordered())
    }

    pub fn emf(&self) -> Result<Vec<u8>, String> {
        self.check_publication()?;
        crate::vector::emf(self.ordered())
    }

    pub fn export(&self, format: Format) -> Result<String, String> {
        self.check_publication()?;
        let parts = self.ordered();
        match format {
            Format::Tikz => crate::tikz::write(parts),
            _ => publication::svg(parts, format),
        }
    }
    /// In-editor preview, including incomplete constructions. Use export for publication.
    pub fn svg(&self) -> String {
        publication::svg(self.ordered(), Format::Svg)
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
