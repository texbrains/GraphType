//! Compiled scene state, native open validation, dependency queries and measurements.
use super::{check_color, Document, Item};
use crate::construction::Construction;
use crate::syntax::{self, Location, Program};
use crate::{messages as msg, Declaration, Frame, Kind, Measurement, Quantity, Shape};
use std::collections::HashSet;

#[derive(Clone, Default)]
pub struct Scene {
    pub(crate) doc: Document,
    pub(crate) geometry: Construction,
    pub(crate) decls: Vec<Declaration>,
    pub(super) locations: Vec<Location>,
}

impl Scene {
    pub fn document(&self) -> &Document {
        &self.doc
    }
    pub fn declarations(&self) -> &[Declaration] {
        &self.decls
    }
    pub fn shape(&self, name: &str) -> Option<Shape> {
        self.geometry.shape(name)
    }

    /// Evaluated mathematical path, retaining actual line and Bezier elements.
    /// This is the world-space boundary interface for later region operations.
    pub fn curve_geometry(&self, name: &str) -> Option<std::sync::Arc<crate::CurveGeometry>> {
        self.geometry.curve_geometry(name)
    }
    pub fn sampled_locus(&self, name: &str) -> bool {
        self.geometry.sampled_locus(name)
    }
    pub fn curve_crossing(&self, name: &str) -> Option<[f64; 3]> {
        self.geometry.crossing(name)
    }
    pub fn path_geometry(&self, name: &str) -> Option<kurbo::BezPath> {
        Some((*self.geometry.path(name)?).clone())
    }
    pub fn region_geometry(&self, name: &str) -> Option<std::sync::Arc<crate::RegionGeometry>> {
        self.geometry.region(name)
    }

    /// Immutable evaluated function closure, with the current captured scalar values.
    pub fn bound_function(
        &self,
        name: &str,
    ) -> Option<std::sync::Arc<crate::numeric::BoundFunction>> {
        self.geometry.bound_function(name)
    }

    /// Stable diagnostic identifiers without source text or object names.
    /// A dependent whose input is undefined does not repeat its root warning.
    pub fn geometry_diagnostics(&self) -> Vec<(u32, usize, &'static str)> {
        self.decls
            .iter()
            .enumerate()
            .filter_map(|(index, decl)| {
                Some((
                    self.doc.objects[&decl.name].id,
                    decl.line,
                    self.geometry.warning_code(index)?,
                ))
            })
            .collect()
    }

    /// Localized presentation paired with the unchanged stable diagnostic identity.
    pub fn geometry_diagnostic_details(&self) -> Vec<(u32, usize, &'static str, String)> {
        self.decls
            .iter()
            .enumerate()
            .filter_map(|(index, decl)| {
                Some((
                    self.doc.objects[&decl.name].id,
                    decl.line,
                    self.geometry.warning_code(index)?,
                    msg::warning(&decl.name, self.geometry.warning_text(index)?),
                ))
            })
            .collect()
    }

    pub fn quantity(&self, decl: &Declaration) -> Option<Quantity> {
        decl.kind
            .quantity()
            .or_else(|| decl.measured(&self.decls, &self.geometry))
    }

    /// For a measurement label return the value of its target, never its anchor.
    pub fn measurement(&self, decl: &Declaration) -> Option<Measurement> {
        let shape = self.shape(&decl.name)?;
        match &decl.kind {
            Kind::Measure(target) => self.shape(target)?.measurement(),
            _ => shape.measurement(),
        }
    }

    pub fn measurement_text(&self, decl: &Declaration) -> Option<String> {
        let quantity = decl.measured(&self.decls, &self.geometry)?;
        let style = &self.doc.objects.get(&decl.name)?.style;
        Some(quantity.format(self.measurement(decl)?, style))
    }

    pub fn frame(&self) -> Frame {
        self.doc.frame.unwrap_or_else(|| Frame::fit(self))
    }

    pub(super) fn index(&self, name: &str) -> Result<usize, String> {
        self.geometry
            .index(name)
            .ok_or_else(|| msg::missing_object(name))
    }

    pub(super) fn editable(&self, name: &str) -> Result<usize, String> {
        let index = self.index(name)?;
        if self.doc.objects[name].locked {
            return Err(msg::locked(name));
        }
        Ok(index)
    }

    pub(super) fn item_mut(&mut self, name: &str) -> Result<&mut Item, String> {
        self.doc
            .objects
            .get_mut(name)
            .ok_or_else(|| msg::missing_object(name))
    }

    pub fn dependents(&self, name: &str) -> Result<Vec<String>, String> {
        Ok(self
            .geometry
            .dependents(self.index(name)?)
            .into_iter()
            .map(|i| self.decls[i].name.clone())
            .collect())
    }

    pub(super) fn closure(
        &self,
        names: &[String],
        geometry_only: bool,
    ) -> Result<HashSet<String>, String> {
        if names.is_empty() {
            return Err(msg::inconsistent_objects().into());
        }
        let mut included = HashSet::new();
        let mut pending = names.to_vec();
        while let Some(name) = pending.pop() {
            if included.insert(name.clone()) {
                let kind = &self.decls[self.index(&name)?].kind;
                // Legend swatches and named curve equations depend on appearance or definition, not positions.
                let refs = match kind {
                    Kind::Legend { inputs, .. } if geometry_only => &inputs[..1],
                    Kind::CurveLabel { inputs } if geometry_only => &inputs[..1],
                    _ => kind.references(),
                };
                pending.extend(refs.iter().cloned());
            }
        }
        Ok(included)
    }

    /// An arbitrary expression need not transform equivariantly when free
    /// points are moved. Never claim a rigid translation through that closure.
    pub(super) fn non_rigid_kind(kind: &Kind) -> bool {
        matches!(
            kind,
            Kind::ExpressionPoint { .. } | Kind::GeometryValue { .. } | Kind::CurveOperation { .. }
        )
    }

    pub(super) fn check_rigid_closure(&self, names: &HashSet<String>) -> Result<(), String> {
        if let Some(d) = self
            .decls
            .iter()
            .find(|d| names.contains(&d.name) && Self::non_rigid_kind(&d.kind))
        {
            return Err(msg::expression_point_movement(&d.name));
        }
        Ok(())
    }

    pub fn dependents_many(&self, names: &[String]) -> Result<Vec<String>, String> {
        if names.is_empty() {
            return Err(msg::inconsistent_objects().into());
        }
        let indices = names
            .iter()
            .map(|name| self.index(name))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(self
            .geometry
            .dependents_of(&indices)
            .into_iter()
            .map(|i| self.decls[i].name.clone())
            .collect())
    }

    fn reclaimable_helper(&self, name: &str) -> bool {
        self.doc
            .objects
            .get(name)
            .is_some_and(|item| item.auto_helper && item.hidden && !item.locked)
            && self
                .index(name)
                .is_ok_and(|i| matches!(self.decls[i].kind, Kind::Point(..)))
    }

    /// Compute real references, including invisible, undefined and numerical objects.
    /// An unrelated existing orphan is never reclaimed as a side effect of deletion.
    pub fn deletion_helpers(&self, names: &[String]) -> Result<Vec<String>, String> {
        let mut removed: HashSet<_> = names.iter().cloned().collect();
        removed.extend(self.dependents_many(names)?);
        let candidates: HashSet<_> = self
            .decls
            .iter()
            .filter(|d| removed.contains(&d.name))
            .flat_map(|d| d.kind.references())
            .collect();
        let live: HashSet<_> = self
            .decls
            .iter()
            .filter(|d| !removed.contains(&d.name))
            .flat_map(|d| d.kind.references())
            .collect();
        Ok(self
            .decls
            .iter()
            .filter(|d| {
                !removed.contains(&d.name)
                    && candidates.contains(&d.name)
                    && !live.contains(&d.name)
                    && self.reclaimable_helper(&d.name)
            })
            .map(|d| d.name.clone())
            .collect())
    }

    pub fn orphan_helpers(&self) -> Vec<String> {
        let live: HashSet<_> = self
            .decls
            .iter()
            .flat_map(|d| d.kind.references())
            .collect();
        self.decls
            .iter()
            .filter(|d| !live.contains(&d.name) && self.reclaimable_helper(&d.name))
            .map(|d| d.name.clone())
            .collect()
    }

    pub fn inputs_of(&self, name: &str) -> Result<Vec<String>, String> {
        let mut inputs = self.closure(&[name.to_owned()], false)?;
        inputs.remove(name);
        Ok(self
            .decls
            .iter()
            .filter(|d| inputs.contains(&d.name))
            .map(|d| d.name.clone())
            .collect())
    }

    pub(super) fn cleanup_helpers_source(&self, names: &[String]) -> Result<String, String> {
        let eligible: HashSet<_> = self.orphan_helpers().into_iter().collect();
        if names.is_empty() || names.iter().any(|n| !eligible.contains(n)) {
            return Err(msg::drawing_input().into());
        }
        let lines = names
            .iter()
            .map(|n| self.index(n).map(|i| self.decls[i].line))
            .collect::<Result<HashSet<_>, _>>()?;
        Ok(syntax::remove_lines(&self.doc.source, &lines))
    }

    pub(super) fn delete_many_source(
        &self,
        names: &[String],
        cascade: bool,
    ) -> Result<String, String> {
        let dependents = self.dependents_many(names)?;
        for name in names {
            self.editable(name)?;
        }
        if !cascade && !dependents.is_empty() {
            return Err(msg::in_use(names.join(", "), dependents.join(", ")));
        }
        let mut lines = HashSet::new();
        for name in names
            .iter()
            .chain(dependents.iter())
            .chain(self.deletion_helpers(names)?.iter())
        {
            lines.insert(self.decls[self.editable(name)?].line);
        }
        Ok(syntax::remove_lines(&self.doc.source, &lines))
    }

    pub(super) fn delete_source(&self, name: &str, cascade: bool) -> Result<String, String> {
        self.delete_many_source(&[name.to_owned()], cascade)
    }

    pub fn open(doc: Document) -> Result<Self, String> {
        if let Some(frame) = doc.frame {
            frame.validate()?;
        }
        if let Some(scale) = &doc.publication {
            scale.validate()?;
        }
        let Program {
            decls,
            order,
            locations,
        } = syntax::compile(&doc.source)?;
        if decls.len() != doc.objects.len() {
            return Err(msg::inconsistent_objects().into());
        }
        let geometry = Construction::evaluate(&decls, order, None);
        let mut seen = HashSet::new();
        for d in &decls {
            let item = doc
                .objects
                .get(&d.name)
                .ok_or_else(|| msg::missing_object(&d.name))?;
            check_color(&item.color)?;
            item.style
                .validate(&d.kind, d.measured(&decls, &geometry))
                .map_err(|e| msg::line(d.line, e))?;
            if item.offset.is_some() {
                d.check_label(item.offset)?;
            }
            if item.auto_helper
                && (!matches!(d.kind, Kind::Point(..)) || !item.hidden || item.locked)
            {
                return Err(msg::drawing_input().into());
            }
            if item.label_hidden {
                d.check_point()?;
            }
            if item.id == 0 || !seen.insert(item.id) {
                return Err(msg::invalid_id(&d.name));
            }
        }
        Ok(Self {
            doc,
            decls,
            locations,
            geometry,
        })
    }
}
