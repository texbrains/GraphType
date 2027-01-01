//! Plot sampling/cache integrated with the same retained Paint::Mark paths as
//! canvas, SVG, PDF, EMF and TikZ. No sampled point is a scene declaration.
use super::{
    DisplayList, Frame, Graphic, Ink, InkKind, Kind, Obstacle, Obstacles, Paint, Point, Scene,
    Shape,
};
use crate::messages as msg;
use crate::numeric::Expr;
use crate::plot::{sample, CoordinateSystem, PlotSamples, SampleBudget};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct CachedPlot {
    coordinates: CoordinateSystem,
    domain: [f64; 2],
    expression: Expr,
    values: Vec<f64>,
    pub samples: Arc<PlotSamples>,
}

impl CachedPlot {
    pub fn has_domain(&self) -> bool {
        self.domain[0].max(self.coordinates.x_range[0])
            < self.domain[1].min(self.coordinates.x_range[1])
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
    let Kind::Function {
        expression,
        inputs,
        domain,
    } = &decl.kind
    else {
        unreachable!("plot declaration")
    };
    let Some(Shape::Coordinates(coordinates)) = scene.shape(&inputs[0]) else {
        return Err(msg::point_projection(&decl.name));
    };
    let mut resolve = BTreeMap::new();
    let mut values = Vec::with_capacity(inputs.len() - 1);
    for name in &inputs[1..] {
        let Some(Shape::Scalar(value)) = scene.shape(name) else {
            return Err(msg::point_projection(&decl.name));
        };
        values.push(value);
        resolve.insert(name.as_str(), value);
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
            && old.expression == *expression
            && old.values == values
            && !old.samples.exhausted
            && budget.reserve(old.samples.evaluations, old.samples.work)
    });
    let cache = if let Some(old) = cached {
        old.clone()
    } else {
        let samples = sample(
            coordinates,
            *domain,
            (width * quality, height * quality),
            budget,
            expression.node_count(),
            |x| {
                expression
                    .eval(Some(x), |name| resolve.get(name).copied())
                    .ok()
            },
            |range| expression.enclosure_on(range, |name| resolve.get(name).copied()),
        );
        CachedPlot {
            coordinates,
            domain: *domain,
            expression: expression.clone(),
            values,
            samples: Arc::new(samples),
        }
    };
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
