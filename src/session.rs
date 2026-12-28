//! Editing transactions shared by the desktop and MCP. Only desktop views have frame serials.
use graphtype::{messages as msg, DisplayList, Edit, Editor, Scene, Shape};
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

fn measure(shape: Option<Shape>) -> Value {
    match shape {
        Some(Shape::Point(point) | Shape::Formula(point)) => json!(point),
        Some(Shape::Circle(circle)) => circle.radius.into(),
        Some(Shape::Segment([a, b]) | Shape::Arrow([a, b])) => (b.0 - a.0).hypot(b.1 - a.1).into(),
        Some(Shape::Triangle([a, b, c])) => {
            let cross = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
            (cross.abs() / 2.0).into()
        }
        None => Value::Null,
    }
}

fn objects(scene: &Scene, desktop: bool) -> Value {
    let items = &scene.document().objects;
    let rows = scene.declarations().iter().map(|d| {
        let item = &items[&d.name];
        let mut row =
            json!({"id":item.id,"name":d.name,"kind":d.kind.appearance().0,"color":item.color});
        if let Some(offset) = item.offset {
            row["offset"] = json!(offset);
        }
        if desktop {
            row["line"] = d.line.into();
            row["inputs"] = d
                .kind
                .references()
                .iter()
                .map(|name| items[name].id)
                .collect();
            row["measure"] = measure(scene.shape(&d.name));
        }
        row
    });
    Value::Array(rows.collect())
}

// Qt indexes QString by UTF-16 code unit. Split only at Unicode scalar boundaries.
fn text_edit(before: &str, after: &str) -> Value {
    let shared = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum::<usize>();
    let start = before[..shared].encode_utf16().count();
    let (before, after) = (&before[shared..], &after[shared..]);
    let suffix = before
        .chars()
        .rev()
        .zip(after.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(c, _)| c.len_utf8())
        .sum::<usize>();
    json!([
        start,
        before[..before.len() - suffix].encode_utf16().count(),
        &after[..after.len() - suffix]
    ])
}

fn changes(scene: &Scene, before: &Scene) -> Value {
    let doc = scene.document();
    let old = before.document();
    let mut delta = json!({});
    let source_changed = doc.source != old.source;
    if source_changed {
        delta["textEdit"] = text_edit(&old.source, &doc.source);
    }
    if doc.frame != old.frame {
        delta["frame"] = json!(doc.frame);
    }
    if doc.objects != old.objects
        || scene
            .declarations()
            .iter()
            .zip(before.declarations())
            .any(|(a, b)| {
                a.name != b.name || a.line != b.line || a.kind.references() != b.kind.references()
            })
    {
        delta["objects"] = objects(scene, true);
    } else if source_changed {
        // Compare committed world geometry, even if the last preview already
        // drew the final positions. A moving object can retain its measurement.
        for d in scene.declarations() {
            let now = scene.shape(&d.name);
            let was = before.shape(&d.name);
            if now != was {
                let value = measure(now);
                if value != measure(was) {
                    delta["measurements"][doc.objects[&d.name].id.to_string()] = value;
                }
            }
        }
    }
    delta
}

fn graphics(reply: &mut Value, list: &DisplayList, previous: Option<&DisplayList>) {
    let mut updates = Vec::new();
    for (key, node) in &list.nodes {
        let old = previous.and_then(|last| last.nodes.get(key));
        if old.is_some_and(|prior| node.unchanged(prior)) {
            continue;
        }
        let mut item = json!({"key":key,"id":node.id,"layer":node.layer,"order":node.order,
                             "offset":node.offset,"bounds":node.paint_bounds()});
        if old.is_none_or(|prior| !node.same_ink(prior)) {
            item["body"] = json!(node.body());
        }
        if let Some(point) = node.point() {
            item["point"] = json!(point);
        }
        if let Some((name, anchor)) = node.label() {
            item["label"] = json!({"name":name,"anchor":anchor});
        }
        updates.push(item);
    }
    let removed = previous
        .iter()
        .flat_map(|last| last.nodes.keys())
        .filter(|key| !list.nodes.contains_key(key))
        .map(|key| Value::from(*key));
    reply["upsert"] = Value::Array(updates);
    reply["remove"] = Value::Array(removed.collect());
    reply["center"] = json!(list.frame.center);
    reply["scale"] = list.frame.scale.into();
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

    pub fn export(&self) -> Result<String, String> {
        Ok(DisplayList::build(self.editor.current(), self.last.as_ref())?.svg())
    }

    pub fn automate(&mut self, batch: Option<Value>) -> Result<Value, String> {
        let describe = |scene: &Scene| {
            let list = DisplayList::build(scene, None)?;
            let mut marks: Vec<_> = list
                .nodes
                .values()
                .filter(|n| n.point().is_some())
                .collect();
            marks.sort_unstable_by_key(|n| n.order);
            let points: Vec<_> = marks.iter().filter_map(|n| n.point()).collect();
            Ok(
                json!({"source":scene.document().source,"objects":objects(scene,false),"points":points,
                      "warnings":list.warnings,"center":list.frame.center,"scale":list.frame.scale}),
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

    pub fn request(&mut self, mut request: Value) -> Result<Value, String> {
        let op = request["op"]
            .as_str()
            .ok_or_else(msg::missing_op)?
            .to_owned();
        let reset = self.last.is_none() || matches!(op.as_str(), "inspect" | "open" | "new");
        let previous = self.last.as_ref().filter(|_| !reset);
        let preview = if matches!(op.as_str(), "move" | "label") {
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
            let list = DisplayList::build(draft, previous)?;
            let delta = if preview || reset {
                json!({})
            } else {
                changes(draft, before)
            };
            Ok((list, delta))
        };
        let editor = &mut self.editor;
        let (next, mut result) = match op.as_str() {
            "export" => return Ok(json!({"ok":true,"svg":self.export()?})),
            "inspect" => (DisplayList::build(editor.current(), None)?, json!({})),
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
                let list = DisplayList::build(&scene, None)?;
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
            _ => editor.edit(vec![decode::<Edit>(request)?], preview, prepare)?,
        };
        if reset {
            result["document"] = json!(editor.current().document());
            result["objects"] = objects(editor.current(), true);
        }
        if !preview {
            result["warnings"] = json!(next.warnings);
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
