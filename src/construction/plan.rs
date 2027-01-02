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
}

impl Plan {
    fn new(decls: &[Declaration], order: Vec<usize>) -> Self {
        let indices: BTreeMap<_, _> = decls
            .iter()
            .enumerate()
            .map(|(i, d)| (d.name.clone(), i))
            .collect();
        let mut dependents = vec![Vec::new(); decls.len()];
        for (rank, &index) in order.iter().enumerate() {
            for parent in decls[index].kind.references() {
                dependents[indices[parent]].push(rank);
            }
        }
        Self {
            indices,
            order,
            dependents,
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
                (s.decls[old].kind == *kind
                    && kind
                        .references()
                        .iter()
                        .all(|n| s.geometry.result(n) == result.result(n)))
                .then(|| s.geometry.results[old].clone())
            });
            result.results[index] = cached.unwrap_or_else(|| result.construct(kind));
        }
        result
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
            self.results[index] = self.construct(&decls[index].kind);
            pending.extend(&self.plan.dependents[index]);
        }
        while let Some(rank) = pending.pop_first() {
            let next = self.plan.order[rank];
            let value = self.construct(&decls[next].kind);
            if self.results[next] != value {
                self.results[next] = value;
                pending.extend(&self.plan.dependents[next]);
            }
        }
    }
}
