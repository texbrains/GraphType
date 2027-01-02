//! Apply one document operation to an isolated scene draft.
use super::{ArrangeMode, Clipboard, Document, Item, MathFont, PublicationScale, Scene};
use crate::construction::Construction;
use crate::syntax::{self, Program};
use crate::{messages as msg, Kind, Point, Style, StyleEdit};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub enum Edit {
    Apply {
        source: String,
    },
    Append {
        source: String,
    },
    #[serde(rename = "appendDocument")]
    AppendDocument {
        document: Document,
    },
    #[serde(rename = "draw")]
    Draw {
        mode: super::DrawingMode,
        points: Vec<super::DrawingNode>,
        #[serde(default)]
        arities: Vec<usize>,
        #[serde(default)]
        branch: Option<u8>,
        #[serde(default)]
        content: Option<String>,
    },
    #[serde(rename = "keepHelper")]
    KeepHelper {
        name: String,
    },
    #[serde(rename = "cleanupHelpers")]
    CleanupHelpers {
        names: Vec<String>,
    },
    Construct {
        mode: super::drawing::SelectionMode,
        ids: Vec<u32>,
        #[serde(default)]
        parameters: Vec<f64>,
    },
    Fit,
    #[serde(rename = "setSlider")]
    SetSlider {
        name: String,
        value: f64,
    },
    #[serde(rename = "setScalar")]
    SetScalar {
        name: String,
        expression: String,
    },
    #[serde(rename = "setFunction")]
    SetFunction {
        name: String,
        expression: String,
    },
    #[serde(rename = "setExpressionPoint")]
    SetExpressionPoint {
        name: String,
        expressions: Vec<String>,
    },
    #[serde(rename = "setCurveOperation")]
    SetCurveOperation {
        name: String,
        definition: String,
    },
    #[serde(rename = "setRegion")]
    SetRegion {
        name: String,
        definition: String,
    },
    #[serde(rename = "setPath")]
    SetPath {
        name: String,
        definition: String,
    },
    #[serde(rename = "setPlaneCurve")]
    SetPlaneCurve {
        name: String,
        expressions: Vec<String>,
    },
    #[serde(rename = "setCurve")]
    SetCurve {
        name: String,
        expressions: Vec<String>,
        domain: [f64; 2],
    },
    #[serde(rename = "publicationScale")]
    PublicationScale {
        #[serde(deserialize_with = "Deserialize::deserialize")]
        publication: Option<PublicationScale>,
    },
    #[serde(rename = "mathFont")]
    MathFont {
        font: MathFont,
    },
    Paste {
        payload: Clipboard,
        offset: Point,
    },
    Translate {
        names: Vec<String>,
        delta: Point,
    },
    Arrange {
        names: Vec<String>,
        mode: ArrangeMode,
    },
    #[serde(rename = "deleteMany")]
    DeleteMany {
        names: Vec<String>,
        #[serde(default)]
        cascade: bool,
    },
    Move {
        name: String,
        x: f64,
        y: f64,
    },
    Label {
        name: String,
        #[serde(deserialize_with = "Deserialize::deserialize")]
        offset: Option<Point>,
    },
    Rename {
        name: String,
        to: String,
    },
    Style(StyleEdit),
    ResetStyle {
        name: String,
    },
    Visibility {
        name: String,
        visible: bool,
    },
    PointLabel {
        name: String,
        visible: bool,
    },
    Lock {
        name: String,
        locked: bool,
    },
    Delete {
        name: String,
        #[serde(default)]
        cascade: bool,
    },
}

impl Scene {
    pub(super) fn update(&mut self, edit: Edit, last_id: &mut u32) -> Result<(), String> {
        let replacing = matches!(edit, Edit::Apply { .. });
        let source = match edit {
            Edit::Apply { source } => source,
            Edit::Draw {
                mode,
                points,
                arities,
                branch,
                content,
            } => return self.draw(mode, points, arities, branch, content, last_id),
            Edit::Construct {
                mode,
                ids,
                parameters,
            } => return self.construct_selection(mode, ids, parameters, last_id),
            Edit::KeepHelper { name } => {
                self.editable(&name)?;
                self.item_mut(&name)?.auto_helper = false;
                return Ok(());
            }
            Edit::CleanupHelpers { names } => {
                let text = self.cleanup_helpers_source(&names)?;
                self.doc.frame = Some(self.frame());
                text
            }
            Edit::SetSlider { name, value } => {
                self.editable(&name)?;
                let source = syntax::set_slider(&self.doc.source, &name, value)?;
                if source == self.doc.source {
                    return Ok(());
                }
                source
            }
            Edit::SetScalar { name, expression } => {
                self.editable(&name)?;
                let source = syntax::set_scalar(&self.doc.source, &name, &expression)?;
                if source == self.doc.source {
                    return Ok(());
                }
                source
            }
            Edit::SetFunction { name, expression } => {
                self.editable(&name)?;
                let source = syntax::set_function(&self.doc.source, &name, &expression)?;
                if source == self.doc.source {
                    return Ok(());
                }
                source
            }
            Edit::SetExpressionPoint { name, expressions } => {
                self.editable(&name)?;
                let source = syntax::set_expression_point(&self.doc.source, &name, &expressions)?;
                if source == self.doc.source {
                    return Ok(());
                }
                source
            }
            Edit::SetCurveOperation { name, definition } => {
                self.editable(&name)?;
                let source = syntax::set_curve_operation(&self.doc.source, &name, &definition)?;
                if source == self.doc.source {
                    return Ok(());
                }
                source
            }
            Edit::SetRegion { name, definition } => {
                self.editable(&name)?;
                let source = syntax::set_region(&self.doc.source, &name, &definition)?;
                if source == self.doc.source {
                    return Ok(());
                }
                source
            }
            Edit::SetPath { name, definition } => {
                self.editable(&name)?;
                let source = syntax::set_path(&self.doc.source, &name, &definition)?;
                if source == self.doc.source {
                    return Ok(());
                }
                source
            }
            Edit::SetPlaneCurve { name, expressions } => {
                self.editable(&name)?;
                let source = syntax::set_plane_curve(&self.doc.source, &name, &expressions)?;
                if source == self.doc.source {
                    return Ok(());
                }
                source
            }
            Edit::SetCurve {
                name,
                expressions,
                domain,
            } => {
                self.editable(&name)?;
                let source = syntax::set_curve(&self.doc.source, &name, &expressions, domain)?;
                if source == self.doc.source {
                    return Ok(());
                }
                source
            }
            Edit::PublicationScale { publication } => {
                if let Some(scale) = &publication {
                    scale.validate()?;
                }
                self.doc.publication = publication.filter(|s| *s != PublicationScale::default());
                return Ok(());
            }

            Edit::MathFont { font } => {
                self.doc.math_font = font;
                return Ok(());
            }
            Edit::Append { source } => {
                if source.is_empty() {
                    return Ok(());
                }
                self.doc.frame = Some(self.frame());
                let mut text = self.doc.source.clone();
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&source);
                text
            }
            Edit::AppendDocument { document } => {
                let donor = Self::open(document)?;
                let names = self.import_names(&donor);
                let mut source = syntax::instantiate(&donor.doc.source, &names, (0., 0.))?;
                if source.is_empty() {
                    return Ok(());
                }
                // Separate the two source sections while retaining every donor
                // comment, blank line and unaffected token verbatim.
                if !self.doc.source.is_empty()
                    && !self.doc.source.ends_with("\n\n")
                    && !source.starts_with('\n')
                {
                    source.insert(0, '\n');
                }
                let fit_empty = self.decls.is_empty() && self.doc.frame.is_none();
                self.update(Edit::Append { source }, last_id)?;
                if fit_empty {
                    self.doc.frame = None;
                }
                self.import_items(&donor.doc.objects, names);
                return Ok(());
            }
            Edit::Paste { payload, offset } => {
                let (names, offset) = self.paste_plan(&payload, offset)?;
                let source = syntax::instantiate(&payload.source, &names, offset)?;
                self.update(Edit::Append { source }, last_id)?;
                let selected = payload.selected.clone();
                let promoted: Vec<_> = selected
                    .iter()
                    .filter_map(|n| names.get(n).cloned())
                    .collect();
                self.import_items(&payload.objects, names);
                for name in promoted {
                    self.item_mut(&name)?.auto_helper = false;
                }
                return Ok(());
            }
            Edit::Translate {
                names,
                delta: (dx, dy),
            } => {
                for name in &names {
                    self.editable(name)?;
                }
                let included = self.closure(&names, true)?;
                self.check_rigid_closure(&included)?;
                let points: Vec<_> = self
                    .decls
                    .iter()
                    .filter_map(|d| {
                        if !included.contains(&d.name) {
                            return None;
                        }
                        match d.kind {
                            Kind::Point(x, y) => Some((d.name.clone(), x + dx, y + dy)),
                            _ => None,
                        }
                    })
                    .collect();
                for (name, _, _) in &points {
                    self.editable(name)?;
                }
                let frame = self.frame();
                let mut changed = Vec::new();
                for (name, x, y) in points {
                    let index = self.index(&name)?;
                    if syntax::move_point(
                        &mut self.doc.source,
                        &mut self.locations,
                        index,
                        &mut self.decls[index],
                        (x, y),
                    )? {
                        changed.push(index);
                    }
                }
                if !changed.is_empty() {
                    self.doc.frame = Some(frame);
                    self.geometry.move_points(&changed, &self.decls);
                }
                return Ok(());
            }
            Edit::Arrange { names, mode } => {
                self.arrange(names, mode)?;
                return Ok(());
            }
            Edit::DeleteMany { names, cascade } => {
                let text = self.delete_many_source(&names, cascade)?;
                self.doc.frame = Some(self.frame());
                text
            }
            Edit::Fit => {
                self.doc.frame = None;
                return Ok(());
            }
            Edit::Visibility { name, visible } => {
                let item = self.item_mut(&name)?;
                item.hidden = !visible;
                if visible {
                    item.auto_helper = false;
                }
                return Ok(());
            }
            Edit::PointLabel { name, visible } => {
                self.decls[self.index(&name)?].check_point()?;
                let item = self.item_mut(&name)?;
                item.label_hidden = !visible;
                if visible {
                    item.auto_helper = false;
                }
                return Ok(());
            }
            Edit::Lock { name, locked } => {
                let item = self.item_mut(&name)?;
                item.locked = locked;
                if locked {
                    item.auto_helper = false;
                }
                return Ok(());
            }
            Edit::Delete { name, cascade } => {
                let text = self.delete_source(&name, cascade)?;
                self.doc.frame = Some(self.frame());
                text
            }
            Edit::Label { name, offset } => {
                let index = self.editable(&name)?;
                self.decls[index].check_label(offset)?;
                self.item_mut(&name)?.offset = offset;
                return Ok(());
            }
            Edit::Move { name, x, y } => {
                let index = self.editable(&name)?;
                let frame = self.frame();
                if syntax::move_point(
                    &mut self.doc.source,
                    &mut self.locations,
                    index,
                    &mut self.decls[index],
                    (x, y),
                )? {
                    self.doc.frame = Some(frame);
                    self.geometry.move_point(index, &self.decls);
                }
                return Ok(());
            }
            Edit::Rename { name, to } => {
                let index = self.editable(&name)?;
                let text = syntax::rename(&self.doc.source, &name, &to)?;
                let mut item = self
                    .doc
                    .objects
                    .remove(&name)
                    .expect("renamed declaration exists");
                item.auto_helper = false;
                self.doc.objects.insert(to.clone(), item);
                self.decls[index].name = to;
                text
            }
            Edit::Style(edit) => {
                let index = self.editable(&edit.name)?;
                let decl = &self.decls[index];
                let item = self.doc.objects.get_mut(&edit.name).expect("editable item");
                edit.apply(item, &decl.kind, decl.measured(&self.decls, &self.geometry))?;
                item.auto_helper = false;
                return Ok(());
            }
            Edit::ResetStyle { name } => {
                let index = self.editable(&name)?;
                let color = self.decls[index].kind.appearance().1;
                let item = self.item_mut(&name)?;
                item.color = color.into();
                item.style = Style::default();
                return Ok(());
            }
        };
        let Program {
            decls,
            order,
            locations,
        } = syntax::compile(&source)?;
        let geometry = Construction::evaluate(&decls, order, Some(self));
        // Compare parsed definitions so comments, formatting and line order stay editable.
        if replacing {
            for previous in &self.decls {
                if self.doc.objects[&previous.name].locked
                    && geometry
                        .index(&previous.name)
                        .is_none_or(|i| decls[i].kind != previous.kind)
                {
                    return Err(msg::locked(&previous.name));
                }
            }
        }
        let old: BTreeMap<_, _> = self
            .decls
            .iter()
            .map(|d| (&d.name, std::mem::discriminant(&d.kind)))
            .collect();
        let mut objects = BTreeMap::new();
        for d in &decls {
            let mut item = if old.get(&d.name) == Some(&std::mem::discriminant(&d.kind)) {
                self.doc.objects[&d.name].clone()
            } else {
                *last_id = last_id.checked_add(1).ok_or_else(msg::no_ids)?;
                Item {
                    id: *last_id,
                    color: d.kind.appearance().1.into(),
                    style: Style::default(),
                    offset: None,
                    hidden: false,
                    label_hidden: false,
                    locked: false,
                    auto_helper: false,
                }
            };
            if item.auto_helper
                && replacing
                && self
                    .geometry
                    .index(&d.name)
                    .is_some_and(|i| self.decls[i].kind != d.kind)
            {
                item.auto_helper = false;
            }
            // An edit can rebind a measurement, or change a path's closed
            // state without changing its object identity. Never accept an
            // incompatible style that would make the saved document unreadable.
            if item.style.unit.is_some() || matches!(d.kind, Kind::Path { .. }) {
                item.style
                    .validate(&d.kind, d.measured(&decls, &geometry))
                    .map_err(|e| msg::line(d.line, e))?;
            }
            objects.insert(d.name.clone(), item);
        }
        self.geometry = geometry;
        self.doc.source = source;
        self.doc.objects = objects;
        self.decls = decls;
        self.locations = locations;
        Ok(())
    }
}
