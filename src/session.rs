//! Editing transactions shared by the desktop and MCP. Only desktop views have frame serials.
use base64::{engine::general_purpose::STANDARD, Engine};
use graphtype::{messages as msg, DisplayList, Edit, Editor, Kind, Scene, Shape};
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

fn geometry_diagnostics(scene: &Scene, list: &DisplayList) -> Value {
    json!(scene
        .geometry_diagnostics()
        .into_iter()
        .chain(list.plot_diagnostics.iter().copied())
        .map(|(id, line, code)| json!({"objectId": id, "line": line, "code": code}))
        .collect::<Vec<_>>())
}

// Derived math values are transported for the inspector/MCP, never stored in
// native document metadata. Keep the numeric fields separate from style edits.
fn numeric_fields(scene: &Scene, d: &graphtype::Declaration) -> Option<Value> {
    let items = &scene.document().objects;
    match &d.kind {
        Kind::Scalar { .. } => {
            let value = match scene.shape(&d.name) {
                Some(Shape::Scalar(value)) => Some(value),
                _ => None,
            };
            Some(json!({"value": value}))
        }
        Kind::Coordinates {
            origin,
            x_range,
            y_range,
            scale,
        } => {
            let point = match scene.shape(origin) {
                Some(Shape::Point(point)) => Some(point),
                _ => None,
            };
            Some(json!({"coord":{"originId":items[origin].id,"origin":point,
                                 "xRange":x_range,"yRange":y_range,"scale":scale,
                                 "defined":scene.shape(&d.name).is_some()}}))
        }
        Kind::Function { inputs, domain, .. } => Some(
            json!({"plot":{"coordinateId":items[&inputs[0]].id,"domain":domain,
                                 "defined":scene.shape(&d.name).is_some()}}),
        ),
        _ => None,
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
        if let Some(fields) = numeric_fields(scene, d) {
            for (key, value) in fields.as_object().expect("numeric row fields") {
                row[key] = value.clone();
            }
        }
        let quantity = scene.quantity(d);
        if let Some(q) = quantity {
            row["quantity"] = json!(q);
        }
        if desktop || quantity.is_some() {
            row["measure"] = json!(scene.measurement(d));
        }
        if matches!(d.kind, Kind::Measure(_)) {
            row["display"] = json!(scene.measurement_text(d));
        }
        if desktop {
            row["defaultWidth"] = d.kind.default_width().into();
            if d.kind.is_point() {
                row["defaultPointRadius"] = 7.5.into();
            }
            if let Some(size) = d.kind.default_font_size() {
                row["defaultFontSize"] = size.into();
            }
            row["line"] = d.line.into();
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
    let _profile = graphtype::profile::span("rust_document_delta");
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
    if doc.publication != old.publication {
        delta["publication"] = json!(doc.publication);
    }
    // Persist editable inputs independently of the inspector's derived rows.
    // Renaming is a removal and insertion with the same object ID.
    let items_changed = doc.objects != old.objects;
    if items_changed {
        for (name, item) in &doc.objects {
            if old.objects.get(name) != Some(item) {
                delta["itemUpdates"][name] = json!(item);
            }
        }
        for name in old.objects.keys() {
            if !doc.objects.contains_key(name) {
                delta["itemUpdates"][name] = Value::Null;
            }
        }
    }
    if source_changed
        && (items_changed
            || scene
                .declarations()
                .iter()
                .zip(before.declarations())
                .any(|(a, b)| {
                    a.name != b.name
                        || a.line != b.line
                        || a.kind.appearance().0 != b.kind.appearance().0
                        || a.kind.default_font_size() != b.kind.default_font_size()
                        || a.kind.references() != b.kind.references()
                }))
    {
        delta["objects"] = objects(scene, true);
        return delta;
    }
    for (d, prior_decl) in scene.declarations().iter().zip(before.declarations()) {
        let item = &doc.objects[&d.name];
        let prior = &old.objects[&d.name];
        if source_changed {
            // Only changed numerical rows are sent on a geometric edit, not
            // all 2048 declarations. The normal full schema branch above
            // covers name, reference and object-kind replacements.
            if let Some(fields) = numeric_fields(scene, d) {
                let changed_fields =
                    numeric_fields(before, prior_decl).is_none_or(|prior| prior != fields);
                if changed_fields {
                    delta["numericUpdates"][item.id.to_string()] = fields;
                }
            }
        }
        // Compare against the last commit, even if a preview already drew this frame.
        // A measurement can change while its anchor stays fixed.
        let target = match &d.kind {
            Kind::Measure(target) => target,
            _ => &d.name,
        };
        let changed = source_changed && scene.shape(target) != before.shape(target);
        if changed {
            let value = scene.measurement(d);
            if value != before.measurement(d) {
                delta["measurements"][item.id.to_string()] = json!(value);
            }
        }
        if matches!(d.kind, Kind::Measure(_))
            && (changed
                || item.style.precision != prior.style.precision
                || item.style.unit != prior.style.unit)
        {
            let text = scene.measurement_text(d);
            if text != before.measurement_text(d) {
                delta["displays"][item.id.to_string()] = json!(text);
            }
        }
    }
    delta
}

fn graphics(reply: &mut Value, list: &DisplayList, previous: Option<&DisplayList>) {
    let _profile = graphtype::profile::span("rust_graphics_delta");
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
            if node.is_infinite_line() {
                item["infinite"] = true.into();
            }
        }
        if node.layer == 3 {
            item["kind"] = node.kind.into();
        }
        if node.stroke_opacity() != 1. {
            item["strokeOpacity"] = node.stroke_opacity().into();
        }
        if node.fill_opacity() != 1. {
            item["fillOpacity"] = node.fill_opacity().into();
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
    let bounds = graphtype::profile::span("rust_content_bounds");
    reply["contentBounds"] = json!(list.automatic_region());
    drop(bounds);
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
                      "center":list.frame.center,"scale":list.frame.scale,"publication":scene.document().publication}),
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
            let mut reply = json!({"warnings":list.warnings,"geometryDiagnostics":geometry_diagnostics(self.editor.current(), &list),"publicationError":list.publication_error});
            self.status(&mut reply);
            return Ok(reply);
        }
        if op == "copy" {
            let names: Vec<String> = decode(request["names"].take())?;
            let mut result = json!({"payload":self.editor.current().copy(&names)?});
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
                let mut result = json!({"dependents":dependents,"locked":locked});
                self.status(&mut result);
                return Ok(result);
            }
            let name: String = decode(request["name"].take())?;
            return self.dependencies(&name);
        }
        let reset = self.last.is_none() || matches!(op.as_str(), "inspect" | "open" | "new");
        let previous = self.last.as_ref().filter(|_| !reset);
        let preview = if matches!(op.as_str(), "move" | "label" | "batch" | "translate") {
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
            "export" => {
                let name = request
                    .get("format")
                    .map(|v| v.as_str().ok_or_else(msg::unknown_format))
                    .transpose()?
                    .unwrap_or("svg");
                if let Some(region) = request.get("region") {
                    let list = DisplayList::build_workspace(editor.current(), self.last.as_ref())?;
                    let bounds = match region.as_str() {
                        Some("auto") => list.automatic_region(),
                        Some("paper") => [0., 0., 900., 640.],
                        Some(_) => return Err(msg::export_region().into()),
                        None => decode::<[f64; 4]>(region.clone())?,
                    };
                    let width = request
                        .get("width")
                        .map(|w| decode::<f64>(w.clone()))
                        .transpose()?
                        .or_else(|| {
                            editor
                                .current()
                                .document()
                                .publication
                                .as_ref()
                                .and_then(|s| s.mm_per_world_unit)
                                .map(|mm| {
                                    (bounds[2] - bounds[0]) / list.frame.scale * mm * (96. / 25.4)
                                })
                        });
                    // Output enlargement changes the approximation error in
                    // physical page space. Refine plot strokes without moving
                    // chart labels or modifying editable inputs. The normal
                    // export path still validates the original output width.
                    let quality = width
                        .map(|width| width / (bounds[2] - bounds[0]))
                        .filter(|factor| factor.is_finite() && *factor > 1.)
                        .unwrap_or(1.);
                    let list = if quality > 1. {
                        list.publication_quality(editor.current(), quality)?
                    } else {
                        list
                    };
                    if matches!(name, "pdf" | "emf") {
                        let bytes = if name == "pdf" {
                            list.pdf_region(bounds, width)?
                        } else {
                            list.emf_region(bounds, width)?
                        };
                        return Ok(json!({"ok":true,"base64":STANDARD.encode(bytes)}));
                    }
                    let format = graphtype::Format::parse(name)?;
                    let key = if format == graphtype::Format::Tikz {
                        "tikz"
                    } else {
                        "svg"
                    };
                    return Ok(json!({"ok":true,(key):list.export_region(format, bounds, width)?}));
                }
                if request.get("width").is_some() {
                    return Err(msg::export_region().into());
                }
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
                let Edit::Paste { ref payload, .. } = edit else {
                    unreachable!()
                };
                let names = editor.current().paste_names(payload)?;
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
