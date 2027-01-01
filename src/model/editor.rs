//! Atomic transactions, revision and history management.
use super::{Edit, Scene};
use crate::{messages as msg, syntax};
use std::collections::VecDeque;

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
