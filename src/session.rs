//! Thin JSON boundary for the Qt child process and MCP, with no file access.
use graphtype::{messages as msg, render, Edit, Editor, Scene};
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

fn view(scene: &Scene) -> Result<Value, String> {
    let picture = render(scene)?;
    let doc = scene.document();
    let objects: Vec<_> = scene
        .declarations()
        .iter()
        .map(|d| {
            let item = &doc.objects[&d.name];
            json!({"id":item.id,"name":d.name,"kind":d.kind.appearance().0,"color":item.color})
        })
        .collect();
    Ok(
        json!({"ok":true,"source":doc.source,"document":doc,"points":picture.points,
        "objects":objects,"warnings":picture.warnings,"scale":picture.frame.scale,
        "center":picture.frame.center,"svg":picture.svg}),
    )
}

#[derive(Default)]
pub struct Session(Editor);

impl Session {
    pub fn request(&mut self, mut request: Value) -> Result<Value, String> {
        let editor = &mut self.0;
        let op = request["op"]
            .as_str()
            .ok_or_else(msg::missing_op)?
            .to_owned();
        let mut result = match op.as_str() {
            "inspect" => view(editor.current())?,
            "open" | "new" => {
                let next = if op == "new" {
                    Scene::default()
                } else {
                    Scene::open(decode(request["document"].take())?)?
                };
                let output = view(&next)?;
                editor.open(next);
                output
            }
            "undo" | "redo" => {
                if op == "undo" {
                    editor.undo()?;
                } else {
                    editor.redo()?;
                }
                view(editor.current())?
            }
            "batch" => {
                let batch: Batch = decode(request)?;
                if batch.revision != editor.revision() {
                    return Err(msg::stale().into());
                }
                editor.edit(batch.edits, batch.preview, |draft, _| view(draft))?
            }
            _ => {
                let preview = if op == "move" {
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
                editor.edit(vec![decode(request)?], preview, |draft, _| view(draft))?
            }
        };
        result["revision"] = editor.revision().into();
        result["canUndo"] = editor.can_undo().into();
        result["canRedo"] = editor.can_redo().into();
        Ok(result)
    }
}
