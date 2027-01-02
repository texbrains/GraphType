//! Assemble retained geometry, charts, plots and labels in paint-order phases.
use super::{
    chart, label_layout, marks, plots, DisplayList, Graphic, Handle, HiddenPoint, InkKind,
    Placement,
};
use crate::{messages as msg, placement::Obstacles, Kind, Scene, Shape};
use std::collections::BTreeMap;

// A failed expression point can hide an arbitrary dependency branch even
// when the point itself is hidden. Warn only for missing visible ink in that
// branch, not for unrelated legacy degeneracies or invisible numeric values.
fn derived_unavailable(scene: &Scene, roots: &[usize]) -> Vec<(u32, usize, String)> {
    if roots.is_empty() {
        return Vec::new();
    }
    let mut affected = scene.geometry.dependents_of(roots);
    affected.extend(roots.iter().copied());
    affected
        .into_iter()
        .filter_map(|order| {
            let decl = &scene.decls[order];
            let item = &scene.doc.objects[&decl.name];
            // These cases already supply an explicit publication blocker in
            // the existing missing measurement, coordinate and plot checks.
            let already_checked = matches!(
                decl.kind,
                Kind::Measure(_)
                    | Kind::Coordinates { .. }
                    | Kind::Function { .. }
                    | Kind::Parametric { .. }
                    | Kind::Polar { .. }
                    | Kind::Conic { .. }
                    | Kind::Implicit { .. }
                    | Kind::Path { .. }
                    | Kind::Region { .. }
                    | Kind::CurveOperation { .. }
            );
            let hidden_label = item.label_hidden
                && matches!(
                    decl.kind,
                    Kind::Formula { .. } | Kind::Text { .. } | Kind::CurveLabel { .. }
                );
            let no_paint = item.style.stroke_opacity == Some(0.)
                && (item.style.fill_opacity == Some(0.)
                    || item.style.fill.as_deref().is_none_or(|f| f == "none"));
            if item.hidden
                || item.style.opacity == Some(0.)
                || decl.kind.is_scalar()
                || matches!(decl.kind, Kind::NamedFunction { .. })
                || scene.shape(&decl.name).is_some()
                || already_checked
                || hidden_label
                || no_paint
            {
                return None;
            }
            Some((
                item.id,
                decl.line,
                msg::derived_geometry_undefined(&decl.name),
            ))
        })
        .collect()
}

impl DisplayList {
    pub fn build(scene: &Scene, previous: Option<&Self>) -> Result<Self, String> {
        Self::build_mode(scene, previous, false)
    }

    pub fn build_workspace(scene: &Scene, previous: Option<&Self>) -> Result<Self, String> {
        Self::build_mode(scene, previous, true)
    }

    pub(super) fn build_mode(
        scene: &Scene,
        previous: Option<&Self>,
        unbounded: bool,
    ) -> Result<Self, String> {
        let _display = crate::profile::span("rust_display_list");
        let geometry = crate::profile::span("rust_geometry_ink");
        let frame = scene.frame();
        frame.validate()?;
        let math_font = scene.doc.math_font;
        let previous = previous.filter(|old| {
            old.frame == frame
                && old.unbounded == unbounded
                && old.quality == 1.
                && old.math_font == math_font
        });
        let prior = |key: &u64| previous.and_then(|list| list.nodes.get(key));
        let mut nodes = BTreeMap::new();
        let mut hidden_points = Vec::new();
        let mut obstacles = Obstacles::new();
        obstacles.unbounded = unbounded;
        let outward = label_layout::outward_angles(scene);
        let mut labels = Vec::new();
        let mut charts = Vec::new();
        let mut functions = Vec::new();
        let mut plot_cache = BTreeMap::new();
        let mut plot_diagnostics = Vec::new();
        let mut plot_diagnostic_details = Vec::new();
        let mut plot_warnings = Vec::new();
        let mut undefined = Vec::new();
        let mut undefined_derived = Vec::new();
        let mut dirty = Vec::new();
        for (order, decl) in scene.decls.iter().enumerate() {
            let name = &decl.name;
            let item = &scene.doc.objects[name];
            let Some(shape) = scene.shape(name) else {
                if matches!(
                    decl.kind,
                    Kind::ExpressionPoint { .. } | Kind::CurveOperation { .. }
                ) {
                    undefined_derived.push(order);
                }
                if let Kind::Measure(target) = &decl.kind {
                    if !item.hidden {
                        let message =
                            msg::line(decl.line, msg::undefined_measurement(name, target));
                        plot_diagnostic_details.push((
                            item.id,
                            decl.line,
                            "measurement_undefined",
                            message.clone(),
                            true,
                        ));
                        undefined.push(message);
                    }
                }
                if !item.hidden {
                    let failure = match decl.kind {
                        Kind::Function { .. }
                        | Kind::Parametric { .. }
                        | Kind::Polar { .. }
                        | Kind::Conic { .. }
                        | Kind::Implicit { .. } => {
                            Some(("plot_undefined", msg::plot_undefined(name)))
                        }
                        Kind::Path { .. } => Some(("path_undefined", msg::path_undefined(name))),
                        Kind::CurveOperation { .. } => Some((
                            "curve_operation_undefined",
                            msg::curve_operation_undefined(name),
                        )),
                        Kind::Region { .. } => {
                            Some(("region_undefined", msg::region_undefined(name)))
                        }
                        Kind::Coordinates { .. } => {
                            Some(("coordinates_undefined", msg::coordinates_undefined(name)))
                        }
                        _ => None,
                    };
                    if let Some((code, warning)) = failure {
                        plot_diagnostics.push((item.id, decl.line, code));
                        let message = msg::line(decl.line, warning);
                        plot_diagnostic_details.push((
                            item.id,
                            decl.line,
                            code,
                            message.clone(),
                            true,
                        ));
                        undefined.push(message);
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
            if scene.sampled_locus(name) {
                let message = msg::line(decl.line, msg::locus_sampled(name));
                plot_diagnostics.push((item.id, decl.line, "locus_sampled"));
                plot_diagnostic_details.push((
                    item.id,
                    decl.line,
                    "locus_sampled",
                    message.clone(),
                    false,
                ));
                plot_warnings.push(message);
            }
            if shape == Shape::Region {
                let r = scene.region_geometry(name).expect("evaluated region");
                let issue = if r.underresolved_components > 0 {
                    Some((
                        "region_underresolved",
                        msg::region_underresolved(name, r.underresolved_components),
                        true,
                    ))
                } else if r.unresolved_cells > 0 || r.incomplete_operands {
                    Some((
                        "region_unresolved",
                        msg::region_unresolved(name, r.unresolved_cells),
                        !r.publishable(),
                    ))
                } else if r.empty() {
                    Some(("region_empty", msg::region_empty(name), false))
                } else {
                    None
                };
                if let Some((code, warning, block)) = issue {
                    let message = msg::line(decl.line, warning);
                    plot_diagnostics.push((item.id, decl.line, code));
                    plot_diagnostic_details.push((
                        item.id,
                        decl.line,
                        code,
                        message.clone(),
                        block,
                    ));
                    if block {
                        undefined.push(message)
                    } else {
                        plot_warnings.push(message)
                    }
                }
                if r.empty() {
                    continue;
                }
            }
            if matches!(shape, Shape::Scalar(_) | Shape::FunctionDefinition) {
                continue; // Scalars and reusable function definitions have no ink.
            }
            if matches!(shape, Shape::Function | Shape::Implicit | Shape::Conic(_)) {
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
                    && (!matches!(shape,Shape::Path) || matches!(&node.ink.body,
                        crate::paint::Paint::Path{path,..}
                        if marks::project_path(scene,frame,order).is_ok_and(|candidate|candidate.elements()==path)))
                    && (!matches!(shape,Shape::Region) || matches!(&node.ink.body,
                        crate::paint::Paint::Path{path,..}
                        if marks::project_region(scene,frame,order).is_ok_and(|candidate|candidate.elements()==path)))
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

        for (id, line, warning) in derived_unavailable(scene, &undefined_derived) {
            plot_diagnostics.push((id, line, "derived_geometry_undefined"));
            let message = msg::line(line, warning);
            plot_diagnostic_details.push((
                id,
                line,
                "derived_geometry_undefined",
                message.clone(),
                true,
            ));
            undefined.push(message);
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
            if let Some((code, warning, block)) =
                plots::plot_issue(&decl.name, &cache, mark.is_some())
            {
                plot_diagnostics.push((item.id, decl.line, code));
                let text = msg::line(decl.line, warning);
                plot_diagnostic_details.push((item.id, decl.line, code, text.clone(), block));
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
        label_layout::place(
            scene,
            previous,
            unbounded,
            labels,
            &mut nodes,
            &mut obstacles,
            &mut dirty,
        )?;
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
            plot_diagnostic_details,
            plot_cache,
            quality: 1.,
            math_font,
            unbounded,
        })
    }
}
