//! Object metadata and diagnostics shared by desktop and MCP responses.
use graphtype::{DisplayList, Kind, Scene, Shape};
use serde_json::{json, Value};

pub(super) fn geometry_diagnostics(scene: &Scene, list: &DisplayList) -> Value {
    json!(scene
        .geometry_diagnostics()
        .into_iter()
        .chain(list.plot_diagnostics.iter().copied())
        .map(|(id, line, code)| json!({"objectId": id, "line": line, "code": code}))
        .collect::<Vec<_>>())
}

// Derived math values are transported for the inspector/MCP, never stored in
// native document metadata. Keep the numeric fields separate from style edits.
pub(super) fn numeric_fields(scene: &Scene, d: &graphtype::Declaration) -> Option<Value> {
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

pub(super) fn objects(scene: &Scene, desktop: bool) -> Value {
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
