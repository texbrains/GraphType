//! Editing transactions shared by the desktop and MCP. Only desktop views have frame serials.
mod curve_preview;
mod document_delta;
mod drawing_preview;
mod graphics_delta;
mod publication;
mod rows;

use self::document_delta::changes;
use self::graphics_delta::graphics;
use self::rows::{geometry_diagnostics, objects};
use graphtype::{messages as msg, DisplayList, Edit, Editor, Scene};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Batch {
    revision: u64,
    preview: bool,
    edits: Vec<Edit>,
}

fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(msg::decode)
}

#[derive(Default)]
pub struct Session {
    editor: Editor,
    last: Option<DisplayList>,
    serial: u64,
}

impl Session {
    fn status(&self, result: &mut Value) {
        result["ok"] = true.into();
        result["revision"] = self.editor.revision().into();
        result["canUndo"] = self.editor.can_undo().into();
        result["canRedo"] = self.editor.can_redo().into();
    }

    pub fn export(&self, format: graphtype::Format) -> Result<String, String> {
        DisplayList::build(self.editor.current(), self.last.as_ref())?.export(format)
    }

    pub fn automate(&mut self, batch: Option<Value>) -> Result<Value, String> {
        let describe = |scene: &Scene| {
            let list = DisplayList::build(scene, None)?;
            let handles: std::collections::HashMap<_, _> = list
                .nodes
                .values()
                .filter_map(|node| node.point())
                .chain(list.hidden_points.iter().map(|p| &p.point))
                .map(|point| (&point.name, point))
                .collect();
            let points: Vec<_> = scene
                .declarations()
                .iter()
                .filter_map(|decl| handles.get(&decl.name))
                .collect();
            Ok(
                json!({"source":scene.document().source,"objects":objects(scene,false),"points":points,
                      "warnings":list.warnings,"geometryDiagnostics":geometry_diagnostics(scene, &list),"publicationError":list.publication_error,
                      "center":list.frame.center,"scale":list.frame.scale,"publication":scene.document().publication,"mathFont":scene.document().math_font}),
            )
        };
        let mut result = if let Some(args) = batch {
            let batch: Batch = decode(args)?;
            if batch.revision != self.editor.revision() {
                return Err(msg::stale().into());
            }
            self.editor
                .edit(batch.edits, batch.preview, |draft, _| describe(draft))?
        } else {
            describe(self.editor.current())?
        };
        self.status(&mut result);
        Ok(result)
    }

    pub fn dependencies(&self, name: &str) -> Result<Value, String> {
        let scene = self.editor.current();
        let dependents = scene.dependents(name)?;
        let locked: Vec<_> = dependents
            .iter()
            .filter(|child| scene.document().objects[*child].locked)
            .collect();
        let mut result = json!({"dependents":dependents,"locked":locked,"inputs":scene.inputs_of(name)?,"helpers":scene.deletion_helpers(&[name.to_owned()])?});
        self.status(&mut result);
        Ok(result)
    }

    pub fn request(&mut self, mut request: Value) -> Result<Value, String> {
        let op = request["op"]
            .as_str()
            .ok_or_else(msg::missing_op)?
            .to_owned();
        if op == "language" {
            let language = request["language"].as_str().unwrap_or_default();
            let previous_language = msg::current_language();
            msg::set_language(language)?;
            let list = match DisplayList::build_workspace(self.editor.current(), self.last.as_ref())
            {
                Ok(list) => list,
                Err(error) => {
                    msg::set_language(previous_language)?;
                    return Err(error);
                }
            };
            let mut reply = json!({"warnings":list.warnings,"geometryDiagnostics":geometry_diagnostics(self.editor.current(), &list),"diagnosticDetails":rows::diagnostic_details(self.editor.current(), &list),"undefinedObjects":rows::undefined_objects(self.editor.current()),"publicationError":list.publication_error});
            // Only a known rejected editor draft is requested. Validate through
            // the same transaction and workspace renderer, but never commit or
            // emit a frame, change serial/revision, or touch undo/redo.
            if let Some(source) = request.get("draft").and_then(Value::as_str) {
                let validation = self.editor.edit(
                    vec![Edit::Apply {
                        source: source.to_owned(),
                    }],
                    true,
                    |draft, _| DisplayList::build_workspace(draft, self.last.as_ref()).map(|_| ()),
                );
                reply["draftDiagnostic"] = match validation {
                    Ok(()) => Value::Null,
                    Err(message) => json!({"line":msg::error_line(&message),"message":message}),
                };
            }
            self.status(&mut reply);
            return Ok(reply);
        }
        if op == "drawPreview" {
            if request["revision"].as_u64() != Some(self.editor.revision()) {
                return Err(msg::stale().into());
            }
            let edit: Edit = decode(request["edit"].take())?;
            if !matches!(edit, Edit::Draw { .. }) {
                return Err(msg::drawing_input().into());
            }
            let mut reply = self.editor.edit(vec![edit], true, |draft, _| {
                drawing_preview::describe(draft)
            })?;
            self.status(&mut reply);
            return Ok(reply);
        }
        if op == "curvePreview" {
            let mut result =
                curve_preview::request(request, self.editor.current().document().math_font)?;
            self.status(&mut result);
            return Ok(result);
        }
        if op == "copy" {
            let names: Vec<String> = decode(request["names"].take())?;
            let mut result = json!({"payload":self.editor.current().copy(&names)?});
            self.status(&mut result);
            return Ok(result);
        }
        if op == "curveDomain" {
            let id: u32 = decode(request["id"].take())?;
            let scene = self.editor.current();
            let name = scene
                .document()
                .objects
                .iter()
                .find(|(_, item)| item.id == id)
                .map(|(n, _)| n)
                .ok_or_else(msg::drawing_input)?;
            let curve = scene.curve_geometry(name).ok_or_else(msg::drawing_input)?;
            let mut result = json!({"domain":curve.domain});
            self.status(&mut result);
            return Ok(result);
        }
        if op == "helperPreview" {
            let mut result = json!({"helpers":self.editor.current().orphan_helpers()});
            self.status(&mut result);
            return Ok(result);
        }
        if op == "dependencies" {
            if request.get("names").is_some() {
                let names: Vec<String> = decode(request["names"].take())?;
                let scene = self.editor.current();
                let dependents = scene.dependents_many(&names)?;
                let locked: std::collections::BTreeSet<_> = names
                    .iter()
                    .chain(&dependents)
                    .filter(|name| scene.document().objects[*name].locked)
                    .collect();
                let mut result = json!({"dependents":dependents,"locked":locked,"helpers":scene.deletion_helpers(&names)?});
                self.status(&mut result);
                return Ok(result);
            }
            let name: String = decode(request["name"].take())?;
            return self.dependencies(&name);
        }
        let reset = self.last.is_none() || matches!(op.as_str(), "inspect" | "open" | "new");
        let previous = self.last.as_ref().filter(|_| !reset);
        let preview = if matches!(
            op.as_str(),
            "move" | "label" | "batch" | "translate" | "setSlider" | "setCurve"
        ) {
            request
                .as_object_mut()
                .expect("op belongs to an object")
                .remove("preview")
                .map(decode)
                .transpose()?
                .unwrap_or(false)
        } else {
            false
        };
        let prepare = |draft: &Scene, before: &Scene| {
            let list = DisplayList::build_workspace(draft, previous)?;
            let delta = if preview || reset {
                json!({})
            } else {
                changes(draft, before)
            };
            Ok((list, delta))
        };
        let editor = &mut self.editor;
        let (next, mut result) = match op.as_str() {
            "export" => return self.export_request(&request),
            "inspect" => (
                DisplayList::build_workspace(editor.current(), None)?,
                json!({}),
            ),
            "open" | "new" => {
                let scene = if op == "new" {
                    if let Some(source) = request.get("source") {
                        let mut example = Editor::default();
                        let apply = Edit::Apply {
                            source: decode(source.clone())?,
                        };
                        example.edit(vec![apply], true, |draft, _| Ok(draft.clone()))?
                    } else {
                        Scene::default()
                    }
                } else {
                    Scene::open(decode(request["document"].take())?)?
                };
                let list = DisplayList::build_workspace(&scene, None)?;
                editor.open(scene);
                (list, json!({}))
            }
            "undo" | "redo" => {
                let before = editor.current().clone();
                if op == "undo" {
                    editor.undo()?;
                } else {
                    editor.redo()?;
                }
                prepare(editor.current(), &before)?
            }
            "batch" => {
                let edits: Vec<Edit> = decode(request["edits"].take())?;
                editor.edit(edits, preview, prepare)?
            }
            "draw" | "construct" => {
                let edit: Edit = decode(request)?;
                editor.edit(vec![edit], false, |draft, before| {
                    let (list, mut result) = prepare(draft, before)?;
                    let root = draft.declarations().last().expect("draw appends a root");
                    result["createdId"] = json!(draft.document().objects[&root.name].id);
                    Ok((list, result))
                })?
            }
            "appendDocument" => {
                let edit: Edit = decode(request)?;
                editor.edit(vec![edit], false, |draft, before| {
                    let (list, mut result) = prepare(draft, before)?;
                    let imported: Vec<_> = draft
                        .declarations()
                        .iter()
                        .filter(|d| !before.document().objects.contains_key(&d.name))
                        .collect();
                    result["pasted"] = json!(imported.iter().map(|d| &d.name).collect::<Vec<_>>());
                    result["pastedIds"] = json!(imported
                        .iter()
                        .map(|d| draft.document().objects[&d.name].id)
                        .collect::<Vec<_>>());
                    Ok((list, result))
                })?
            }
            "paste" => {
                let edit: Edit = decode(request)?;
                let Edit::Paste {
                    ref payload,
                    offset,
                } = edit
                else {
                    unreachable!()
                };
                let (names, effective) = editor.current().paste_plan(payload, offset)?;
                let selected: std::collections::BTreeSet<_> =
                    payload.selected.iter().cloned().collect();
                let pasted: Vec<_> = selected.iter().map(|name| names[name].clone()).collect();
                editor.edit(vec![edit], false, |draft, before| {
                    let (list, mut result) = prepare(draft, before)?;
                    let ids: Vec<_> = pasted
                        .iter()
                        .map(|name| draft.document().objects[name].id)
                        .collect();
                    result["pasted"] = json!(pasted);
                    result["pastedIds"] = json!(ids);
                    if effective != offset {
                        result["pasteInPlace"] = true.into();
                        result["appliedOffset"] = json!(effective);
                    }
                    Ok((list, result))
                })?
            }
            _ => editor.edit(vec![decode::<Edit>(request)?], preview, prepare)?,
        };
        if reset {
            result["document"] = json!(editor.current().document());
            result["objects"] = objects(editor.current(), true);
        }
        if !preview {
            result["warnings"] = json!(next.warnings);
            result["geometryDiagnostics"] = geometry_diagnostics(editor.current(), &next);
            result["diagnosticDetails"] = rows::diagnostic_details(editor.current(), &next);
            result["undefinedObjects"] = rows::undefined_objects(editor.current());
            result["publicationError"] = json!(next.publication_error);
        }
        self.status(&mut result);
        graphics(&mut result, &next, previous);
        result["reset"] = reset.into();
        result["base"] = if reset { 0 } else { self.serial }.into();
        self.serial += 1;
        result["serial"] = self.serial.into();
        self.last = Some(next);
        Ok(result)
    }
}
