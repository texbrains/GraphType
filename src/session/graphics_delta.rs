//! Desktop frame protocol, independent of editable document metadata.
use graphtype::DisplayList;
use serde_json::{json, Value};

pub(super) fn graphics(reply: &mut Value, list: &DisplayList, previous: Option<&DisplayList>) {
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
