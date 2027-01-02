//! Compact world-space preview of the actual temporary construction. No
//! display frame, publication list, serial, object ID or history is emitted.
use graphtype::{messages as msg, Scene, Shape};
use serde_json::{json, Value};

pub(super) fn describe(scene: &Scene) -> Result<Value, String> {
    let d = scene.declarations().last().ok_or_else(msg::drawing_input)?;
    let shape = scene.shape(&d.name).ok_or_else(msg::drawing_degenerate)?;
    let mut ghost = match shape {
        Shape::Point(p) => json!({"kind":"point","points":[p]}),
        Shape::Line(p) => json!({"kind":"line","points":p}),
        Shape::Segment(p) | Shape::Arrow(p) => json!({"kind":"segment","points":p}),
        Shape::Circle(c) => json!({"kind":"circle","points":[c.center],"radius":c.radius}),
        Shape::Triangle(p) => json!({"kind":"triangle","points":p}),
        Shape::Angle(p, right) => json!({"kind":"angle","points":p,"right":right}),
        Shape::Ticks(p, count, parallel) => {
            json!({"kind":"ticks","points":p,"count":count,"parallel":parallel})
        }
        Shape::Formula(p) => json!({"kind":"label","points":[p],"text":scene.measurement_text(d)}),
        _ => return Err(msg::drawing_input().into()),
    };
    if let Some(graphtype::Measurement::Scalar(value)) = shape.measurement() {
        ghost["value"] = json!(value);
    }
    Ok(json!({"ghost":ghost}))
}
