//! Editing transactions shared by the desktop and MCP. Only desktop views have frame serials.
use base64::{engine::general_purpose::STANDARD, Engine};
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
        Some(Shape::Line([a, b])) => (b.1 - a.1)
            .atan2(b.0 - a.0)
            .to_degrees()
            .rem_euclid(180.)
            .into(),
        Some(Shape::Angle([a, b, c], _)) => {
            let (u, v) = ((a.0 - b.0, a.1 - b.1), (c.0 - b.0, c.1 - b.1));
            (u.0 * v.1 - u.1 * v.0)
                .abs()
                .atan2(u.0 * v.0 + u.1 * v.1)
                .to_degrees()
                .into()
        }
        Some(Shape::Segment([a, b]) | Shape::Arrow([a, b]) | Shape::Ticks([a, b], _, _)) => {
            (b.0 - a.0).hypot(b.1 - a.1).into()
        }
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
        let mut row = json!(item);
        row["name"] = json!(d.name);
        row["kind"] = d.kind.appearance().0.into();
        row["inputs"] = d
            .kind
            .references()
            .iter()
            .map(|name| items[name].id)
            .collect();
        if desktop {
            row["defaultWidth"] = d.kind.default_width().into();
            if let Some(size) = d.kind.default_font_size() {
                row["defaultFontSize"] = size.into();
            }
            row["line"] = d.line.into();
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
    // The source and object identities are stable for style, lock and visibility edits.
    if !source_changed {
        for ((name, item), prior) in doc.objects.iter().zip(old.objects.values()) {
            if item != prior {
                delta["itemUpdates"][name] = json!(item);
            }
        }
        return delta;
    }
    if doc.objects != old.objects
        || scene
            .declarations()
            .iter()
            .zip(before.declarations())
            .any(|(a, b)| {
                a.name != b.name
                    || a.line != b.line
                    || a.kind.default_font_size() != b.kind.default_font_size()
                    || a.kind.references() != b.kind.references()
            })
    {
        delta["objects"] = objects(scene, true);
    } else {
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
                             "locked":node.locked,"offset":node.offset,"bounds":node.paint_bounds()});
        // Point and label records already carry their names. Construction tools
        // need the source name and kind only for selectable geometry.
        if node.layer < 2 {
            item["name"] = node.name().into();
            item["kind"] = node.kind.into();
        }
        if node.opacity() != 1. {
            item["opacity"] = node.opacity().into();
        }
        if old.is_none_or(|prior| !node.same_ink(prior)) {
            item["body"] = json!(node.body());
            if let Some(pattern) = node.dash_pattern() {
                item["body"]["dash"] = json!(pattern);
            }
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
    if previous.is_none_or(|old| old.hidden_points != list.hidden_points) {
        reply["hiddenPoints"] = json!(list.hidden_points);
    }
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

    pub fn dependencies(&self, name: &str) -> Result<Value, String> {
        let scene = self.editor.current();
        let dependents = scene.dependents(name)?;
        let locked: Vec<_> = dependents
            .iter()
            .filter(|child| scene.document().objects[*child].locked)
            .collect();
        let mut result = json!({"dependents":dependents,"locked":locked});
        self.status(&mut result);
        Ok(result)
    }

    pub fn request(&mut self, mut request: Value) -> Result<Value, String> {
        let op = request["op"]
            .as_str()
            .ok_or_else(msg::missing_op)?
            .to_owned();
        if op == "dependencies" {
            let name: String = decode(request["name"].take())?;
            return self.dependencies(&name);
        }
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
            "export" => {
                let name = request
                    .get("format")
                    .map(|v| v.as_str().ok_or_else(msg::unknown_format))
                    .transpose()?
                    .unwrap_or("svg");
                if matches!(name, "pdf" | "emf") {
                    let page = DisplayList::build(editor.current(), self.last.as_ref())?;
                    let bytes = if name == "pdf" {
                        page.pdf()?
                    } else {
                        page.emf()?
                    };
                    return Ok(json!({"ok":true,"base64":STANDARD.encode(bytes)}));
                }
                let format = graphtype::Format::parse(name)?;
                let key = if format == graphtype::Format::Tikz {
                    "tikz"
                } else {
                    "svg"
                };
                return Ok(json!({"ok":true,(key):self.export(format)?}));
            }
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
