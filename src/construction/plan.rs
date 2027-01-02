//! Dependency plan, cached construction results and incremental evaluation.
use super::evaluate::{ResultShape, Warning};
use super::Shape;
use crate::{messages as msg, Declaration, Scene};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Indices refer to source order. Each outgoing edge holds the dependent's
/// position in the evaluation order, so a shared descendant runs only once.
#[derive(Default)]
struct Plan {
    indices: BTreeMap<String, usize>,
    order: Vec<usize>,
    dependents: Vec<Vec<usize>>,
    locus_ancestors: BTreeMap<usize, BTreeSet<usize>>,
}

impl Plan {
    fn new(decls: &[Declaration], order: Vec<usize>) -> Self {
        let indices: BTreeMap<_, _> = decls
            .iter()
            .enumerate()
            .map(|(i, d)| (d.name.clone(), i))
            .collect();
        let mut dependents = vec![Vec::new(); decls.len()];
        let mut locus_ancestors = BTreeMap::new();
        for (rank, &index) in order.iter().enumerate() {
            for parent in decls[index].kind.references() {
                dependents[indices[parent]].push(rank);
            }
            if let crate::Kind::CurveOperation {
                op: crate::CurveOp::Locus,
                inputs,
                ..
            } = &decls[index].kind
            {
                let mut ancestors = BTreeSet::new();
                let mut stack = vec![indices[&inputs[0]]];
                while let Some(i) = stack.pop() {
                    if ancestors.insert(i) {
                        stack.extend(decls[i].kind.references().iter().map(|n| indices[n]));
                    }
                }
                for &i in &ancestors {
                    if !dependents[i].contains(&rank) {
                        dependents[i].push(rank);
                    }
                }
                locus_ancestors.insert(index, ancestors);
            }
        }
        Self {
            indices,
            order,
            dependents,
            locus_ancestors,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Construction {
    plan: Arc<Plan>,
    results: Vec<ResultShape>,
}

impl Construction {
    pub fn index(&self, name: &str) -> Option<usize> {
        self.plan.indices.get(name).copied()
    }

    pub fn shape(&self, name: &str) -> Option<Shape> {
        self.results[self.index(name)?].shape
    }

    pub fn path(&self, name: &str) -> Option<Arc<kurbo::BezPath>> {
        self.results[self.index(name)?].path.clone()
    }
    pub fn region(&self, name: &str) -> Option<Arc<crate::RegionGeometry>> {
        self.results[self.index(name)?].region.clone()
    }
    pub fn curve_geometry(&self, name: &str) -> Option<Arc<crate::CurveGeometry>> {
        let result = self.result(name)?;
        if result.sampled_locus {
            return None;
        }
        if let Some(curve) = &result.curve {
            return Some(curve.clone());
        }
        let curve = match result.shape? {
            Shape::Path => crate::CurveGeometry::path(result.path.clone()?)?,
            Shape::Line(p) => crate::CurveGeometry::line(p, false),
            Shape::Segment(p) | Shape::Arrow(p) => crate::CurveGeometry::line(p, true),
            Shape::Circle(c) => crate::CurveGeometry::circle(c),
            _ => return None,
        };
        Some(Arc::new(curve))
    }
    pub fn field(&self, name: &str) -> Option<Arc<crate::FieldGeometry>> {
        self.result(name)?.field.clone()
    }
    pub fn sampled_locus(&self, name: &str) -> bool {
        self.result(name).is_some_and(|r| r.sampled_locus)
    }
    pub fn crossing(&self, name: &str) -> Option<[f64; 3]> {
        self.result(name)?.crossing
    }
    pub fn bound_function(&self, name: &str) -> Option<Arc<crate::numeric::BoundFunction>> {
        self.results[self.index(name)?].bound.clone()
    }

    fn result(&self, name: &str) -> Option<&ResultShape> {
        self.results.get(self.index(name)?)
    }

    /// Follow every downstream reference, including currently degenerate shapes.
    /// Return declaration indices so the result is in source order even with forward references.
    pub fn dependents(&self, index: usize) -> BTreeSet<usize> {
        self.dependents_of(&[index])
    }

    /// Traverse the union of descendants once, including shared branches.
    /// Exclude the selected roots, preserving declaration order.
    pub fn dependents_of(&self, indices: &[usize]) -> BTreeSet<usize> {
        let mut found: BTreeSet<_> = indices.iter().copied().collect();
        let mut pending: Vec<_> = found.iter().copied().collect();
        while let Some(parent) = pending.pop() {
            for &rank in &self.plan.dependents[parent] {
                let child = self.plan.order[rank];
                if found.insert(child) {
                    pending.push(child);
                }
            }
        }
        for index in indices {
            found.remove(index);
        }
        found
    }

    pub fn warnings(&self) -> Vec<String> {
        self.plan
            .indices
            .iter()
            .filter_map(|(name, &index)| {
                self.results[index]
                    .warning
                    .map(|s| msg::warning(name, s.text()))
            })
            .collect()
    }

    pub fn warning_code(&self, index: usize) -> Option<&'static str> {
        self.results.get(index)?.warning.map(Warning::code)
    }

    pub fn warning_text(&self, index: usize) -> Option<&'static str> {
        self.results.get(index)?.warning.map(Warning::text)
    }

    pub fn evaluate(decls: &[Declaration], order: Vec<usize>, previous: Option<&Scene>) -> Self {
        let _profile = crate::profile::span("rust_dependency_evaluate");
        let mut result = Self {
            plan: Arc::new(Plan::new(decls, order)),
            results: vec![ResultShape::default(); decls.len()],
        };
        for &index in &result.plan.order {
            let Declaration { name, kind, .. } = &decls[index];
            let cached = previous.and_then(|s| {
                let old = s.geometry.index(name)?;
                let ancestors_same = result.plan.locus_ancestors.get(&index).is_none_or(|a| {
                    a.iter().all(|&i| {
                        let n = &decls[i].name;
                        s.geometry.index(n).is_some_and(|old| {
                            s.decls[old].kind == decls[i].kind
                                && s.geometry.result(n) == result.result(n)
                        })
                    })
                });
                (ancestors_same
                    && s.decls[old].kind == *kind
                    && kind
                        .references()
                        .iter()
                        .all(|n| s.geometry.result(n) == result.result(n)))
                .then(|| s.geometry.results[old].clone())
            });
            result.results[index] = cached.unwrap_or_else(|| result.construct_at(index, decls));
        }
        result
    }

    fn construct_at(&self, index: usize, decls: &[Declaration]) -> ResultShape {
        if self.plan.locus_ancestors.contains_key(&index) {
            return self.locus(index, decls).unwrap_or(ResultShape {
                warning: Some(Warning::CurveOperation),
                ..Default::default()
            });
        }
        self.construct(&decls[index].kind)
    }
    fn locus(&self, index: usize, decls: &[Declaration]) -> Option<ResultShape> {
        use crate::{CurveOp, Kind};
        let Kind::CurveOperation {
            op: CurveOp::Locus,
            parameters,
            inputs,
        } = &decls[index].kind
        else {
            return None;
        };
        let slider = self.index(&inputs[1])?;
        let point = self.index(&inputs[0])?;
        let Kind::Slider { range, .. } = decls[slider].kind else {
            return None;
        };
        let values = parameters
            .iter()
            .map(|e| {
                e.eval_with_functions(
                    None,
                    |n| match self.shape(n)? {
                        Shape::Scalar(v) => Some(v),
                        _ => None,
                    },
                    |n| self.bound_function(n),
                )
            })
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        let limits = [values[0], values[1]];
        if limits[0] >= limits[1] || limits[0] < range[0] || limits[1] > range[1] {
            return None;
        }
        let ancestors = &self.plan.locus_ancestors[&index];
        if !ancestors.contains(&slider) || ancestors.len() > 128 {
            return None;
        }
        // Exact special case: a point moving directly along a fixed analytic
        // curve with the slider as native parameter. No scene sampling.
        if let Kind::CurveOperation {
            op: CurveOp::Point,
            parameters,
            inputs: refs,
        } = &decls[point].kind
        {
            let ci = self.index(&refs[0])?;
            if parameters[0].source().trim() == inputs[1] && !self.dependents(slider).contains(&ci)
            {
                let curve = self.curve_geometry(&refs[0])?.restrict(limits)?;
                let path = curve.drawing_path()?;
                return Some(ResultShape {
                    shape: Some(Shape::Path),
                    path: Some(Arc::new(path)),
                    curve: Some(Arc::new(curve)),
                    ..Default::default()
                });
            }
        }
        // Generic trajectory: sample only the affected ancestor slice in an
        // isolated construction. Never mutate the document, slider or history.
        let changed = self.dependents(slider);
        let varying = self
            .plan
            .order
            .iter()
            .copied()
            .filter(|i| ancestors.contains(i) && changed.contains(i))
            .collect::<Vec<_>>();
        if varying.len() > 32
            || varying.iter().any(|&i| {
                matches!(
                    decls[i].kind,
                    Kind::Region { .. }
                        | Kind::CurveOperation {
                            op: CurveOp::Locus
                                | CurveOp::Trim
                                | CurveOp::Intersection
                                | CurveOp::LevelIntersection,
                            ..
                        }
                )
            })
        {
            return None;
        }
        // Screen each interval, rather than just the 129 sampled parameter
        // values. A varying scalar capture must supply its entire range;
        // substituting the current slider value can hide a pole. Unsupported
        // varying captures are uncertain, not constants.
        let screen = |r: [f64; 2]| -> Option<()> {
            let mut ranges = BTreeMap::from([(slider, r)]);
            for &j in &varying {
                let resolve = |n: &str| {
                    let i = self.index(n)?;
                    if let Some(r) = ranges.get(&i) {
                        return Some(*r);
                    }
                    if changed.contains(&i) {
                        return None;
                    }
                    match self.shape(n)? {
                        Shape::Scalar(v) => Some([v, v]),
                        _ => None,
                    }
                };
                let calls = |n: &str| {
                    let i = self.index(n)?;
                    if changed.contains(&i) {
                        return None;
                    }
                    self.bound_function(n)
                };
                let enclose = |e: &crate::numeric::Expr| e.enclosure_with_ranges(resolve, calls);
                match &decls[j].kind {
                    Kind::Scalar { expression, .. } => {
                        let r = enclose(expression)?;
                        ranges.insert(j, r);
                    }
                    Kind::ExpressionPoint {
                        x_expression,
                        y_expression,
                        ..
                    } => {
                        for e in [x_expression, y_expression] {
                            let r = enclose(e)?;
                            if !r.into_iter().all(|v| crate::syntax::coordinate(v).is_ok()) {
                                return None;
                            }
                        }
                    }
                    Kind::CurveOperation {
                        op: CurveOp::Point,
                        parameters,
                        inputs,
                    } => {
                        let r = enclose(&parameters[0])?;
                        let ci = self.index(&inputs[0])?;
                        if !changed.contains(&ci) {
                            self.curve_geometry(&inputs[0])?.enclosure(r)?;
                        }
                    }
                    _ => {}
                }
            }
            Some(())
        };
        let at = |i: usize| {
            if i == 128 {
                limits[1]
            } else {
                (limits[1] - limits[0]).mul_add(i as f64 / 128., limits[0])
            }
        };
        let mut pending: Vec<_> = (0..128).map(|i| ([at(i), at(i + 1)], 0u8)).collect();
        let mut work = 0usize;
        while let Some((r, depth)) = pending.pop() {
            work += 1;
            if work > 1024 {
                return None;
            }
            if screen(r).is_none() {
                if depth >= 4 {
                    return None;
                }
                let m = r[0].midpoint(r[1]);
                if m == r[0] || m == r[1] {
                    return None;
                }
                pending.push(([r[0], m], depth + 1));
                pending.push(([m, r[1]], depth + 1));
            }
        }
        let mut snapshot = self.clone();
        let mut path = kurbo::BezPath::new();
        let mut first = None;
        let mut different = false;
        for i in 0..=128 {
            let t = if i == 128 {
                limits[1]
            } else {
                (limits[1] - limits[0]).mul_add(i as f64 / 128., limits[0])
            };
            snapshot.results[slider] = ResultShape {
                shape: Some(Shape::Scalar(t)),
                ..Default::default()
            };
            for &j in &varying {
                snapshot.results[j] = snapshot.construct(&decls[j].kind);
            }
            let Shape::Point(p) = snapshot.results[point].shape? else {
                return None;
            };
            if !p.0.is_finite() || !p.1.is_finite() {
                return None;
            }
            if let Some(q) = first {
                different |= p != q;
                path.line_to(p)
            } else {
                first = Some(p);
                path.move_to(p)
            }
        }
        different.then(|| ResultShape {
            shape: Some(Shape::Path),
            path: Some(Arc::new(path)),
            sampled_locus: true,
            ..Default::default()
        })
    }

    /// Reuse the plan across drags. Stop propagating when a computed point
    /// is unchanged, e.g. when rounding absorbs a tiny change in its parent.
    pub fn move_point(&mut self, index: usize, decls: &[Declaration]) {
        self.move_points(&[index], decls);
    }

    /// Set every changed free point before recomputing the union of its descendants.
    pub fn move_points(&mut self, indices: &[usize], decls: &[Declaration]) {
        let _profile = crate::profile::span("rust_dependency_evaluate");
        let mut pending: BTreeSet<usize> = BTreeSet::new();
        for &index in indices {
            self.results[index] = self.construct_at(index, decls);
            pending.extend(&self.plan.dependents[index]);
        }
        while let Some(rank) = pending.pop_first() {
            let next = self.plan.order[rank];
            let value = self.construct_at(next, decls);
            if self.results[next] != value {
                self.results[next] = value;
                pending.extend(&self.plan.dependents[next]);
            }
        }
    }
}
