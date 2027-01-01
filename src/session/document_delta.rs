//! Committed editable document and derived object-row deltas.
use super::rows::{numeric_fields, objects};
use graphtype::{Kind, Scene};
use serde_json::{json, Value};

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

pub(super) fn changes(scene: &Scene, before: &Scene) -> Value {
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
    if doc.math_font != old.math_font {
        delta["mathFont"] = if doc.math_font == graphtype::MathFont::default() {
            Value::Null
        } else {
            json!(doc.math_font)
        };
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
                        || a.kind.numeric_queries() != b.kind.numeric_queries()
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
