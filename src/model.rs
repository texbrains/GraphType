//! The saved drawing contains only editable input. Derived geometry and history live in memory.
use crate::construction::Construction;
use crate::syntax::{self, Declaration, Kind, Location, Program};
use crate::{messages as msg, Frame, Measurement, Point, Quantity, Shape, Style, StyleEdit};
use serde::{Deserialize, Serialize};

use std::collections::{BTreeMap, HashSet, VecDeque};

#[path = "arrange.rs"]
mod arrange;
pub use arrange::ArrangeMode;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
    pub id: u32,
    pub color: String,
    #[serde(flatten)]
    pub style: Style,
    /// Label center relative to its anchor, in page units. None requests automatic placement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<Point>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub label_hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

/// Publication scale is independent of geometry, model-unit labels and the camera.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationScale {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mm_per_world_unit: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_unit: Option<String>,
}

impl PublicationScale {
    fn validate(&self) -> Result<(), String> {
        if self
            .mm_per_world_unit
            .is_some_and(|v| !(1e-9..=1e9).contains(&v))
            || self.model_unit.as_ref().is_some_and(|v| {
                v.trim() != v
                    || v.is_empty()
                    || v.chars().count() > 64
                    || v.chars().any(char::is_control)
            })
        {
            return Err(msg::publication_scale().into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publication: Option<PublicationScale>,
    pub source: String,
    pub objects: BTreeMap<String, Item>,
}

/// Editable clipboard fragment: the selected roots plus their complete input closure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clipboard {
    pub source: String,
    pub objects: BTreeMap<String, Item>,
    pub selected: Vec<String>,
}

#[derive(Clone, Default)]
pub struct Scene {
    pub(crate) doc: Document,
    pub(crate) geometry: Construction,
    pub(crate) decls: Vec<Declaration>,
    locations: Vec<Location>,
}

pub(crate) fn check_color(color: &str) -> Result<(), String> {
    if color.len() == 7
        && color.starts_with('#')
        && color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
    {
        Ok(())
    } else {
        Err(msg::invalid_color().into())
    }
}

impl Kind {
    pub fn appearance(&self) -> (&'static str, &'static str) {
        match self {
            Self::Scalar { .. } => ("scalar", "#59657d"),
            Self::Coordinates { .. } => ("coords", "#59657d"),
            Self::Function { .. } => ("plot", "#3565ed"),
            Self::Line(_) => ("line", "#59657d"),
            Self::Intersect(..) | Self::Common(_) => ("intersect", "#8756c5"),
            Self::Foot(_) => ("foot", "#8756c5"),
            Self::Parallel(_) => ("parallel", "#59657d"),
            Self::Perpendicular(_) => ("perpendicular", "#59657d"),
            Self::Bisector(_) => ("bisector", "#3565ed"),
            Self::LineBisector(..) => ("linebisector", "#3565ed"),
            Self::Tangent(..) => ("tangent", "#3565ed"),
            Self::Angle(_) => ("angle", "#e36545"),
            Self::RightAngle(_) => ("rightangle", "#e36545"),
            Self::Ticks(..) => ("ticks", "#252d41"),
            Self::ParallelMark(..) => ("parallelmark", "#252d41"),
            Self::Midpoint(_) => ("midpoint", "#8756c5"),
            Self::Segment(_) => ("segment", "#59657d"),
            Self::Arrow(_) => ("arrow", "#3565ed"),
            Self::Measure(_) => ("measure", "#252d41"),
            Self::Formula { .. } => ("formula", "#252d41"),
            Self::Text { .. } => ("text", "#252d41"),
            Self::Axis { .. } => ("axis", "#45546c"),
            Self::Legend { .. } => ("legend", "#252d41"),
            Self::Circle(_) => ("circle", "#3565ed"),
            Self::Point(..) => ("point", "#252d41"),
            Self::Triangle(_) => ("triangle", "#252d41"),
            Self::Incircle(_) => ("incircle", "#e36545"),
            Self::Circumcircle(_) => ("circumcircle", "#3565ed"),
        }
    }
}

impl Declaration {
    // Resolve the quantity from the declaration, even when the geometry is undefined.
    fn measured(&self, decls: &[Declaration], geometry: &Construction) -> Option<Quantity> {
        let Kind::Measure(target) = &self.kind else {
            return None;
        };
        decls[geometry.index(target)?].kind.quantity()
    }

    fn check_point(&self) -> Result<(), String> {
        if !self.kind.is_point() {
            return Err(msg::line(self.line, msg::not_point(&self.name)));
        }
        Ok(())
    }

    fn check_label(&self, offset: Option<Point>) -> Result<(), String> {
        if !self.kind.is_point()
            && !matches!(
                self.kind,
                Kind::Formula { .. } | Kind::Text { .. } | Kind::Legend { .. } | Kind::Measure(_)
            )
        {
            return Err(msg::line(self.line, msg::no_label(&self.name)));
        }
        if let Some((x, y)) = offset {
            if !(x.abs() <= 10_000. && y.abs() <= 10_000.) {
                return Err(msg::line(self.line, msg::offset_range()));
            }
        }
        Ok(())
    }
}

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
    Fit,
    #[serde(rename = "publicationScale")]
    PublicationScale {
        #[serde(deserialize_with = "Deserialize::deserialize")]
        publication: Option<PublicationScale>,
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
    pub fn document(&self) -> &Document {
        &self.doc
    }
    pub fn declarations(&self) -> &[Declaration] {
        &self.decls
    }
    pub fn shape(&self, name: &str) -> Option<Shape> {
        self.geometry.shape(name)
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

    fn index(&self, name: &str) -> Result<usize, String> {
        self.geometry
            .index(name)
            .ok_or_else(|| msg::missing_object(name))
    }

    fn editable(&self, name: &str) -> Result<usize, String> {
        let index = self.index(name)?;
        if self.doc.objects[name].locked {
            return Err(msg::locked(name));
        }
        Ok(index)
    }

    fn item_mut(&mut self, name: &str) -> Result<&mut Item, String> {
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

    fn closure(&self, names: &[String], geometry_only: bool) -> Result<HashSet<String>, String> {
        if names.is_empty() {
            return Err(msg::inconsistent_objects().into());
        }
        let mut included = HashSet::new();
        let mut pending = names.to_vec();
        while let Some(name) = pending.pop() {
            if included.insert(name.clone()) {
                let kind = &self.decls[self.index(&name)?].kind;
                // Legend swatch references are appearance dependencies, not positions.
                let refs = match kind {
                    Kind::Legend { inputs, .. } if geometry_only => &inputs[..1],
                    _ => kind.references(),
                };
                pending.extend(refs.iter().cloned());
            }
        }
        Ok(included)
    }

    pub fn copy(&self, names: &[String]) -> Result<Clipboard, String> {
        let included = self.closure(names, false)?;
        let selected: HashSet<_> = names.iter().collect();
        let lines: HashSet<_> = self
            .decls
            .iter()
            .filter(|d| included.contains(&d.name))
            .map(|d| d.line)
            .collect();
        let source = self
            .doc
            .source
            .split_inclusive('\n')
            .enumerate()
            .filter(|(i, _)| lines.contains(&(i + 1)))
            .map(|(_, line)| line)
            .collect();
        let objects = self
            .doc
            .objects
            .iter()
            .filter(|(name, _)| included.contains(*name))
            .map(|(name, item)| (name.clone(), item.clone()))
            .collect();
        let selected = self
            .decls
            .iter()
            .filter(|d| selected.contains(&d.name))
            .map(|d| d.name.clone())
            .collect();
        Ok(Clipboard {
            source,
            objects,
            selected,
        })
    }

    fn validated_clipboard(payload: &Clipboard) -> Result<Scene, String> {
        let scene = Self::open(Document {
            frame: None,
            publication: None,
            source: payload.source.clone(),
            objects: payload.objects.clone(),
        })?;
        if scene.closure(&payload.selected, false)?.len() != scene.decls.len() {
            return Err(msg::inconsistent_objects().into());
        }
        Ok(scene)
    }

    /// Keep unused originals, allocate collision-free ASCII names without exceeding the grammar limit.
    pub fn paste_names(&self, payload: &Clipboard) -> Result<BTreeMap<String, String>, String> {
        let source = Self::validated_clipboard(payload)?;
        Ok(self.import_names(&source))
    }

    fn import_names(&self, source: &Scene) -> BTreeMap<String, String> {
        let mut used: HashSet<_> = self.doc.objects.keys().cloned().collect();
        let mut names = BTreeMap::new();
        // Reserve unused originals first, so a generated suffix cannot claim a later original.
        for d in &source.decls {
            if used.insert(d.name.clone()) {
                names.insert(d.name.clone(), d.name.clone());
            }
        }
        for d in &source.decls {
            if names.contains_key(&d.name) {
                continue;
            }
            for number in 2.. {
                let suffix = format!("_{number}");
                let base = &d.name[..d.name.len().min(64 - suffix.len())];
                let candidate = format!("{base}{suffix}");
                if used.insert(candidate.clone()) {
                    names.insert(d.name.clone(), candidate);
                    break;
                }
            }
        }
        names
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

    fn delete_many_source(&self, names: &[String], cascade: bool) -> Result<String, String> {
        let dependents = self.dependents_many(names)?;
        for name in names {
            self.editable(name)?;
        }
        if !cascade && !dependents.is_empty() {
            return Err(msg::in_use(names.join(", "), dependents.join(", ")));
        }
        let mut lines = HashSet::new();
        for name in names.iter().chain(dependents.iter()) {
            lines.insert(self.decls[self.editable(name)?].line);
        }
        Ok(syntax::remove_lines(&self.doc.source, &lines))
    }

    fn delete_source(&self, name: &str, cascade: bool) -> Result<String, String> {
        let index = self.editable(name)?;
        let dependents = self.dependents(name)?;
        if !cascade && !dependents.is_empty() {
            return Err(msg::in_use(name, dependents.join(", ")));
        }
        let mut lines = HashSet::from([self.decls[index].line]);
        for child in dependents {
            lines.insert(self.decls[self.editable(&child)?].line);
        }
        Ok(syntax::remove_lines(&self.doc.source, &lines))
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

    fn import_items(&mut self, objects: &BTreeMap<String, Item>, names: BTreeMap<String, String>) {
        for (old, new) in names {
            let id = self.doc.objects[&new].id;
            let mut item = objects[&old].clone();
            item.id = id;
            self.doc.objects.insert(new, item);
        }
    }

    fn update(&mut self, edit: Edit, last_id: &mut u32) -> Result<(), String> {
        let replacing = matches!(edit, Edit::Apply { .. });
        let source = match edit {
            Edit::Apply { source } => source,
            Edit::PublicationScale { publication } => {
                if let Some(scale) = &publication {
                    scale.validate()?;
                }
                self.doc.publication = publication.filter(|s| *s != PublicationScale::default());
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
                let names = self.paste_names(&payload)?;
                let source = syntax::instantiate(&payload.source, &names, offset)?;
                self.update(Edit::Append { source }, last_id)?;
                self.import_items(&payload.objects, names);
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
                self.item_mut(&name)?.hidden = !visible;
                return Ok(());
            }
            Edit::PointLabel { name, visible } => {
                self.decls[self.index(&name)?].check_point()?;
                self.item_mut(&name)?.label_hidden = !visible;
                return Ok(());
            }
            Edit::Lock { name, locked } => {
                self.item_mut(&name)?.locked = locked;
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
                let item = self
                    .doc
                    .objects
                    .remove(&name)
                    .expect("renamed declaration exists");
                self.doc.objects.insert(to.clone(), item);
                self.decls[index].name = to;
                text
            }
            Edit::Style(edit) => {
                let index = self.editable(&edit.name)?;
                let decl = &self.decls[index];
                let item = self.doc.objects.get_mut(&edit.name).expect("editable item");
                edit.apply(item, &decl.kind, decl.measured(&self.decls, &self.geometry))?;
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
            let item = if old.get(&d.name) == Some(&std::mem::discriminant(&d.kind)) {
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
                }
            };
            // A source edit can rebind an existing label to a different kind of value.
            if item.style.unit.is_some() {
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

pub struct Editor {
    current: Scene,
    undo: VecDeque<Scene>,
    redo: Vec<Scene>,
    revision: u64,
    last_id: u32,
}

impl Editor {
    pub fn new(scene: Scene) -> Self {
        let last_id = scene.doc.objects.values().map(|a| a.id).max().unwrap_or(0);
        Self {
            current: scene,
            undo: VecDeque::new(),
            redo: Vec::new(),
            revision: 0,
            last_id,
        }
    }

    pub fn current(&self) -> &Scene {
        &self.current
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn open(&mut self, scene: Scene) {
        let revision = self.revision + 1;
        *self = Self::new(scene);
        self.revision = revision;
    }

    /// Run all edits on a private copy. Only commit after the caller can present the result.
    pub fn edit<T>(
        &mut self,
        edits: Vec<Edit>,
        preview: bool,
        inspect: impl FnOnce(&Scene, &Scene) -> Result<T, String>,
    ) -> Result<T, String> {
        let clone = crate::profile::span("rust_scene_clone");
        let mut draft = self.current.clone();
        drop(clone);
        let edit_span = crate::profile::span("rust_edit_geometry");
        let mut last_id = self.last_id;
        for edit in edits {
            draft.update(edit, &mut last_id)?;
            syntax::check_source_budget(draft.doc.source.len())?;
        }
        drop(edit_span);
        let result = inspect(&draft, &self.current)?;
        if !preview && self.current.doc != draft.doc {
            self.undo
                .push_back(std::mem::replace(&mut self.current, draft));
            if self.undo.len() > 64 {
                self.undo.pop_front();
            }
            self.redo.clear();
            self.revision += 1;
            self.last_id = last_id;
        }
        Ok(result)
    }
    pub fn undo(&mut self) -> Result<(), String> {
        let before = self.undo.pop_back().ok_or_else(msg::no_undo)?;
        self.redo.push(std::mem::replace(&mut self.current, before));
        self.revision += 1;
        Ok(())
    }
    pub fn redo(&mut self) -> Result<(), String> {
        let after = self.redo.pop().ok_or_else(msg::no_redo)?;
        self.undo
            .push_back(std::mem::replace(&mut self.current, after));
        self.revision += 1;
        Ok(())
    }
}

impl Default for Editor {
    fn default() -> Self {
        Self::new(Scene::default())
    }
}
