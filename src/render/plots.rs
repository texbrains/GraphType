//! Plot sampling/cache integrated with the same retained Paint::Mark paths as
//! canvas, SVG, PDF, EMF and TikZ. No sampled point is a scene declaration.
use super::{DisplayList, Graphic, Ink, InkKind};
use crate::numeric::{polar_enclosure, BoundFunction, Continuity, Expr};
use crate::plot::{
    sample, sample_conic, sample_curve, sample_implicit, Conic, ConicClass, CoordinateSystem,
    CurveCost, PlotSamples, SampleBudget,
};
use crate::{
    messages as msg,
    paint::Paint,
    placement::{Obstacle, Obstacles},
    Frame, Kind, Point, Scene, Shape,
};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct CachedPlot {
    coordinates: CoordinateSystem,
    domain: [f64; 2],
    expression: CurveExpression,
    values: Vec<CapturedInput>,
    pub samples: Arc<PlotSamples>,
}

// A function marker alone cannot key a retained plot. Include the immutable
// bound body and its actual captured values, with identity as the cheap path
// for unchanged closures. Scalar-only plots retain the same value comparison.
#[derive(Clone)]
enum CapturedInput {
    Scalar(f64),
    Function(Arc<BoundFunction>),
}

impl PartialEq for CapturedInput {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Scalar(a), Self::Scalar(b)) => a == b,
            (Self::Function(a), Self::Function(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        }
    }
}

#[derive(Clone, PartialEq)]
enum CurveExpression {
    Explicit(Expr),
    Parametric(Expr, Expr),
    Polar(Expr),
    Conic(Conic),
    Implicit(Expr),
}

impl CachedPlot {
    pub fn has_domain(&self) -> bool {
        match self.expression {
            CurveExpression::Explicit(_) => {
                self.domain[0].max(self.coordinates.x_range[0])
                    < self.domain[1].min(self.coordinates.x_range[1])
            }
            _ => self.domain[0] < self.domain[1],
        }
    }
}

pub(super) fn draw(
    scene: &Scene,
    order: usize,
    projection: (Frame, f64),
    previous: Option<&DisplayList>,
    budget: &mut SampleBudget,
    obstacles: &mut Obstacles,
    obstacle_limit: &mut usize,
) -> Result<(CachedPlot, Option<Graphic>), String> {
    let (frame, quality) = projection;
    let decl = &scene.decls[order];
    let item = &scene.doc.objects[&decl.name];
    let plane_domain;
    let (expression, inputs, domain) = match &decl.kind {
        Kind::Function {
            expression,
            inputs,
            domain,
        } => (
            CurveExpression::Explicit(expression.clone()),
            inputs,
            domain,
        ),
        Kind::Parametric {
            x_expression,
            y_expression,
            inputs,
            domain,
        } => (
            CurveExpression::Parametric(x_expression.clone(), y_expression.clone()),
            inputs,
            domain,
        ),
        Kind::Polar {
            expression,
            inputs,
            domain,
        } => (CurveExpression::Polar(expression.clone()), inputs, domain),
        Kind::Conic { inputs, .. } => {
            let Some(Shape::Conic(conic)) = scene.shape(&decl.name) else {
                return Err(msg::point_projection(&decl.name));
            };
            let Some(Shape::Coordinates(cs)) = scene.shape(&inputs[0]) else {
                return Err(msg::point_projection(&decl.name));
            };
            plane_domain = cs.x_range;
            (CurveExpression::Conic(conic), inputs, &plane_domain)
        }
        Kind::Implicit { expression, inputs } => {
            let Some(Shape::Coordinates(cs)) = scene.shape(&inputs[0]) else {
                return Err(msg::point_projection(&decl.name));
            };
            plane_domain = cs.x_range;
            (
                CurveExpression::Implicit(expression.clone()),
                inputs,
                &plane_domain,
            )
        }
        _ => unreachable!("plot declaration"),
    };
    let Some(Shape::Coordinates(coordinates)) = scene.shape(&inputs[0]) else {
        return Err(msg::point_projection(&decl.name));
    };
    let mut resolve = BTreeMap::new();
    let mut calls = BTreeMap::new();
    let mut values = Vec::with_capacity(inputs.len() - 1);
    for (index, name) in inputs.iter().enumerate().skip(1) {
        if decl.kind.reference_is_function(index) {
            let closure = scene
                .bound_function(name)
                .ok_or_else(|| msg::point_projection(&decl.name))?;
            values.push(CapturedInput::Function(closure.clone()));
            calls.insert(name.as_str(), closure);
        } else {
            let Some(Shape::Scalar(value)) = scene.shape(name) else {
                return Err(msg::point_projection(&decl.name));
            };
            values.push(CapturedInput::Scalar(value));
            resolve.insert(name.as_str(), value);
        }
    }
    let [p, q] = coordinates.corners().map(|p| frame.project(p));
    let (width, height) = (q.0 - p.0, p.1 - q.1);
    if !width.is_finite() || width <= 0. || !height.is_finite() || height <= 0. {
        return Err(msg::point_projection(&decl.name));
    }
    let prior = previous.and_then(|old| old.plot_cache.get(&item.id));
    let cached = prior.filter(|old| {
        old.coordinates == coordinates
            && old.domain == *domain
            && old.expression == expression
            && old.values == values
            && !old.samples.exhausted
            && budget.reserve(old.samples.evaluations, old.samples.work)
    });
    let cache = if let Some(old) = cached {
        old.clone()
    } else {
        let projected = (width * quality, height * quality);
        let resolver = |name: &str| resolve.get(name).copied();
        let function = |name: &str| calls.get(name).cloned();
        // Count every syntactic invocation (including duplicates and lazy
        // branches) for each exact probe AND interval enclosure. Preflight
        // over-budget expanded expressions before sampling: Budget may not
        // be mistaken for a mathematical domain gap by the adaptive sampler.
        let cost = |expr: &Expr| expr.expanded_node_count(function);
        let exhausted = || PlotSamples {
            exhausted: true,
            ..PlotSamples::default()
        };
        let samples = match &expression {
            CurveExpression::Conic(conic) => sample_conic(coordinates, *conic, projected, budget),
            CurveExpression::Implicit(expression) => {
                cost(expression).map_or_else(exhausted, |work| {
                    sample_implicit(
                        coordinates,
                        projected,
                        budget,
                        work,
                        |(x, y)| {
                            expression
                                .eval_local_with_functions(
                                    "x",
                                    x,
                                    |name| if name == "y" { Some(y) } else { resolver(name) },
                                    function,
                                )
                                .ok()
                        },
                        |x, y| expression.enclosure_box_with_functions(x, y, resolver, function),
                    )
                })
            }
            CurveExpression::Explicit(expression) => {
                cost(expression).map_or_else(exhausted, |work| {
                    sample(
                        coordinates,
                        *domain,
                        projected,
                        budget,
                        work,
                        |x| {
                            expression
                                .eval_with_functions(Some(x), resolver, function)
                                .ok()
                        },
                        |range| expression.enclosure_with_functions("x", range, resolver, function),
                    )
                })
            }
            CurveExpression::Parametric(x, y) => cost(x)
                .zip(cost(y))
                .and_then(|(a, b)| a.checked_add(b))
                .map_or_else(exhausted, |work| {
                    sample_curve(
                        coordinates,
                        *domain,
                        projected,
                        budget,
                        CurveCost {
                            evaluations: 2,
                            work,
                        },
                        |t| {
                            Some((
                                x.eval_local_with_functions("t", t, resolver, function)
                                    .ok()?,
                                y.eval_local_with_functions("t", t, resolver, function)
                                    .ok()?,
                            ))
                        },
                        |range| {
                            [
                                x.enclosure_with_functions("t", range, resolver, function),
                                y.enclosure_with_functions("t", range, resolver, function),
                            ]
                        },
                    )
                }),
            CurveExpression::Polar(radius) => cost(radius).map_or_else(exhausted, |work| {
                sample_curve(
                    coordinates,
                    *domain,
                    projected,
                    budget,
                    // Charge the radius including all named call work, plus the
                    // two implicit trig/multiply operations on each visit.
                    CurveCost {
                        evaluations: 1,
                        work: work.saturating_add(4),
                    },
                    |theta| {
                        let r = radius
                            .eval_local_with_functions("theta", theta, resolver, function)
                            .ok()?;
                        let (sin, cos) = theta.sin_cos();
                        Some((r * cos, r * sin))
                    },
                    |range| {
                        let (status, bounds) =
                            radius.enclosure_with_functions("theta", range, resolver, function);
                        match bounds.and_then(|b| polar_enclosure(b, range)) {
                            Some([x, y]) if status == Continuity::Continuous => {
                                [(status, Some(x)), (status, Some(y))]
                            }
                            _ if status == Continuity::Undefined => [(status, None); 2],
                            _ => [(Continuity::Uncertain, None); 2],
                        }
                    },
                )
            }),
        };
        CachedPlot {
            coordinates,
            domain: *domain,
            expression,
            values,
            samples: Arc::new(samples),
        }
    };
    if let Some(point) = cache.samples.point {
        let (x, y) = frame.project(coordinates.map(point));
        if !x.is_finite() || !y.is_finite() {
            return Err(msg::point_projection(&decl.name));
        }
        let width = item
            .style
            .width
            .unwrap_or_else(|| decl.kind.default_width());
        let r = width.max(1.5);
        let graphic = Graphic {
            id: item.id,
            kind: decl.kind.appearance().0,
            locked: item.locked,
            order,
            layer: 1,
            bounds: [
                x - r - width / 2.,
                y - r - width / 2.,
                x + r + width / 2.,
                y + r + width / 2.,
            ],
            offset: (0., 0.),
            placement: None,
            ink: Arc::new(Ink {
                name: decl.name.clone(),
                color: item.color.clone(),
                style: item.style.clone(),
                body: Paint::Circle {
                    circle: [x, y, r],
                    stroke: item.color.clone(),
                    width,
                    fill: item.color.clone(),
                },
                kind: InkKind::Chart,
            }),
        };
        return Ok((cache, Some(graphic)));
    }
    if cache.samples.strokes.is_empty() {
        return Ok((cache, None));
    }
    let key = u64::from(item.id) * 2;
    let old = previous.and_then(|old| old.nodes.get(&key)).filter(|old| {
        cached.is_some_and(|p| Arc::ptr_eq(&p.samples, &cache.samples))
            && old.name() == decl.name
            && old.ink.style == item.style
            && old.ink.color == item.color
    });
    let graphic = if let Some(old) = old {
        Graphic {
            order,
            locked: item.locked,
            ..old.clone()
        }
    } else {
        let projected: Vec<Vec<Point>> = cache
            .samples
            .strokes
            .iter()
            .map(|path| {
                let mut stroke: Vec<_> = path
                    .iter()
                    .map(|&p| frame.project(coordinates.map(p)))
                    .collect();
                stroke.dedup();
                stroke
            })
            .filter(|p| p.len() >= 2)
            .collect();
        if projected.is_empty() {
            return Ok((cache, None));
        }
        let width = item
            .style
            .width
            .unwrap_or_else(|| decl.kind.default_width());
        let pad = width / 2.;
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for &(x, y) in projected.iter().flatten() {
            bounds[0] = bounds[0].min(x - pad);
            bounds[1] = bounds[1].min(y - pad);
            bounds[2] = bounds[2].max(x + pad);
            bounds[3] = bounds[3].max(y + pad);
        }
        if !bounds.iter().all(|v| v.is_finite()) {
            return Err(msg::point_projection(&decl.name));
        }
        Graphic {
            id: item.id,
            kind: decl.kind.appearance().0,
            locked: item.locked,
            order,
            layer: 1,
            bounds,
            offset: (0., 0.),
            placement: None,
            ink: Arc::new(Ink {
                name: decl.name.clone(),
                color: item.color.clone(),
                style: item.style.clone(),
                body: Paint::Mark {
                    strokes: projected,
                    stroke: item.color.clone(),
                    width,
                },
                kind: InkKind::Chart,
            }),
        }
    };
    // Rendering retains every accepted sample; label avoidance uses a
    // bounded subset of real local edges so many curves cannot swamp the
    // existing obstacle search or connect across separate strokes.
    if graphic.visible_ink() && *obstacle_limit > 0 {
        let Paint::Mark { strokes, width, .. } = &graphic.ink.body else {
            unreachable!("plot paths")
        };
        let total: usize = strokes.iter().map(|s| s.len() - 1).sum();
        let n = total.min(128).min(*obstacle_limit);
        let stride = total.div_ceil(n.max(1)).max(1);
        let pad = *width / 2.;
        for (index, pair) in strokes.iter().flat_map(|s| s.windows(2)).enumerate() {
            if index % stride != 0 {
                continue;
            }
            if *obstacle_limit == 0 {
                break;
            }
            let [a, b] = [pair[0], pair[1]];
            obstacles.insert(
                Obstacle::Edge(a, b, pad),
                [
                    a.0.min(b.0) - pad,
                    a.1.min(b.1) - pad,
                    a.0.max(b.0) + pad,
                    a.1.max(b.1) + pad,
                ],
            );
            *obstacle_limit -= 1;
        }
    }
    Ok((cache, Some(graphic)))
}

// Only unresolved intervals with material projected width are publication
// blockers. A subpixel gap at an isolated piecewise boundary remains a warning.
pub(super) fn plot_issue(
    name: &str,
    cache: &CachedPlot,
    visible: bool,
) -> Option<(&'static str, String, bool)> {
    let samples = &cache.samples;
    if let CurveExpression::Conic(conic) = &cache.expression {
        match conic.class {
            ConicClass::Uncertain => {
                return Some(("conic_uncertain", msg::conic_uncertain(name), true))
            }
            ConicClass::WholePlane => {
                return Some(("conic_whole_plane", msg::conic_whole_plane(name), true))
            }
            _ => {}
        }
    }
    if samples.exhausted {
        Some(("plot_budget", msg::plot_budget(name), true))
    } else if !cache.has_domain() {
        Some(("plot_outside_domain", msg::plot_outside_domain(name), false))
    } else if !samples.defined {
        Some(("plot_undefined", msg::plot_undefined(name), true))
    } else if samples.uncertain && matches!(cache.expression, CurveExpression::Implicit(_)) {
        Some((
            "implicit_unresolved",
            msg::implicit_unresolved(name, samples.unresolved_cells),
            !visible || samples.uncertain_width > 1.,
        ))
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
        output.plot_diagnostics.retain(|(_, _, code)| {
            !code.starts_with("plot_")
                && !code.starts_with("conic_")
                && !code.starts_with("implicit_")
        });
        output.plot_diagnostic_details.retain(|(_, _, code, _, _)| {
            !code.starts_with("plot_")
                && !code.starts_with("conic_")
                && !code.starts_with("implicit_")
        });
        for (order, decl) in scene.decls.iter().enumerate() {
            if !matches!(
                scene.shape(&decl.name),
                Some(Shape::Function | Shape::Implicit | Shape::Conic(_))
            ) {
                continue;
            }
            let item = &scene.doc.objects[&decl.name];
            if item.hidden {
                continue;
            }
            let key = u64::from(item.id) * 2;
            let (cache, mark) = draw(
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
                output.plot_diagnostic_details.push((
                    item.id,
                    decl.line,
                    code,
                    text.clone(),
                    block,
                ));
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
}
