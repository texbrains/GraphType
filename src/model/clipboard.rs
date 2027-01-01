//! Transfer complete input closures and remap names and object metadata.
use super::{Document, Item, Scene};
use crate::{messages as msg, Point};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Editable clipboard fragment: the selected roots plus their complete input closure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clipboard {
    pub source: String,
    pub objects: BTreeMap<String, Item>,
    pub selected: Vec<String>,
}

impl Scene {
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
            math_font: crate::MathFont::default(),
            source: payload.source.clone(),
            objects: payload.objects.clone(),
        })?;
        if scene.closure(&payload.selected, false)?.len() != scene.decls.len() {
            return Err(msg::inconsistent_objects().into());
        }
        Ok(scene)
    }

    /// Preserve the entire fragment's mathematical definition when position
    /// expressions make a rigid translation impossible.
    pub fn effective_paste_offset(
        &self,
        payload: &Clipboard,
        offset: Point,
    ) -> Result<Point, String> {
        let source = Self::validated_clipboard(payload)?;
        Ok(Self::clipboard_offset(&source, offset))
    }

    /// Validate once when both name allocation and the offset are needed.
    pub fn paste_plan(
        &self,
        payload: &Clipboard,
        offset: Point,
    ) -> Result<(BTreeMap<String, String>, Point), String> {
        let source = Self::validated_clipboard(payload)?;
        Ok((
            self.import_names(&source),
            Self::clipboard_offset(&source, offset),
        ))
    }

    fn clipboard_offset(source: &Scene, offset: Point) -> Point {
        if source.decls.iter().any(|d| Self::non_rigid_kind(&d.kind)) {
            (0., 0.)
        } else {
            offset
        }
    }

    /// Keep unused originals, allocate collision-free ASCII names without exceeding the grammar limit.
    pub fn paste_names(&self, payload: &Clipboard) -> Result<BTreeMap<String, String>, String> {
        let source = Self::validated_clipboard(payload)?;
        Ok(self.import_names(&source))
    }

    pub(super) fn import_names(&self, source: &Scene) -> BTreeMap<String, String> {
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

    pub(super) fn import_items(
        &mut self,
        objects: &BTreeMap<String, Item>,
        names: BTreeMap<String, String>,
    ) {
        for (old, new) in names {
            let id = self.doc.objects[&new].id;
            let mut item = objects[&old].clone();
            item.id = id;
            self.doc.objects.insert(new, item);
        }
    }
}
