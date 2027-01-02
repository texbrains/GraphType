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

/// UI detail and availability are derived from the accepted model, not from
/// parsing localized warning strings. Stable geometryDiagnostics stays unchanged.
pub(super) fn diagnostic_details(scene: &Scene, list: &DisplayList) -> Value {
    let root = scene.geometry_diagnostic_details().into_iter().map(|(id,line,code,message)|
        json!({"objectId":id,"line":line,"code":code,"message":message,"state":"undefined"}));
    let rendered = list
        .plot_diagnostic_details
        .iter()
        .map(|(id, line, code, message, block)| {
            json!({"objectId":id,"line":line,"code":code,"message":message,
               "state":if *block {"unavailable"} else {"warning"}})
        });
    json!(root.chain(rendered).collect::<Vec<_>>())
}

pub(super) fn undefined_objects(scene: &Scene) -> Value {
    json!(scene
        .declarations()
        .iter()
        .filter(|d| scene.shape(&d.name).is_none())
        .map(|d| scene.document().objects[&d.name].id)
        .collect::<Vec<_>>())
}

// Derived math values are transported for the inspector/MCP, never stored in
// native document metadata. Keep the numeric fields separate from style edits.
pub(super) fn numeric_fields(scene: &Scene, d: &graphtype::Declaration) -> Option<Value> {
    let items = &scene.document().objects;
    match &d.kind {
        Kind::CurveOperation {
            op,
            parameters,
            inputs,
        } => {
            let parameters = parameters.iter().map(|p| p.source()).collect::<Vec<_>>();
            let operands = &inputs[..op.operands()];
            let definition = format!(
                "{}({})",
                op.name(),
                operands
                    .iter()
                    .map(String::as_str)
                    .chain(parameters.iter().copied())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let crossing = scene.curve_crossing(&d.name);
            let representation =
                if matches!(op, graphtype::CurveOp::Trim | graphtype::CurveOp::Locus) {
                    scene.curve_geometry(&d.name)
                } else {
                    None
                };
            Some(json!({"curveOperationInfo":{
                "operation":op.name(),"definition":definition,"operands":operands,"parameters":parameters,
                "defined":scene.shape(&d.name).is_some(),"sampledLocus":scene.sampled_locus(&d.name),
                "domain":representation.as_ref().map(|c|c.domain),
                "approximationResolution":representation.as_ref().and_then(|c|c.drawing_resolution()),
                "rootParameters":crossing.map(|p|if *op==graphtype::CurveOp::LevelIntersection{vec![p[0]]}else{vec![p[0],p[1]]}),
                "residual":crossing.map(|p|p[2])
            }}))
        }
        Kind::Region { spec, inputs } => {
            let region = scene.region_geometry(&d.name);
            let form = match spec {
                graphtype::RegionSpec::Boolean(op) => {
                    json!({"operation":op.name(),"operands":inputs})
                }
                graphtype::RegionSpec::Inequality {
                    expression,
                    relation,
                } => {
                    json!({"operation":"inequality","coordinate":inputs[0],"expression":expression.source(),"relation":relation.name()})
                }
            };
            Some(json!({"regionInfo":{
                "definition":spec.source(inputs),"form":form,"defined":region.is_some(),
                "components":region.as_ref().map(|r|r.components.len()),
                "holes":region.as_ref().map(|r|r.holes()),
                "areaEstimate":region.as_ref().and_then(|r|r.area_estimate()),
                "resolution":region.as_ref().map(|r|r.resolution),
                "unresolvedCells":region.as_ref().map(|r|r.unresolved_cells),
                "unresolvedFraction":region.as_ref().map(|r|r.unresolved_fraction),
                "unresolvedArea":region.as_ref().map(|r|r.unresolved_area),
                "underresolvedComponents":region.as_ref().map(|r|r.underresolved_components),
                "incompleteOperands":region.as_ref().is_some_and(|r|r.incomplete_operands),
                "publishable":region.as_ref().is_some_and(|r|r.publishable())
            }}))
        }
        Kind::Path { spec, inputs } => Some(json!({"pathInfo":{
            "definition":spec.source(inputs),"closed":spec.closed,"segments":spec.verbs.iter().map(|v|v.name()).collect::<Vec<_>>(),
            "pointIds":inputs.iter().map(|name| items[name].id).collect::<Vec<_>>(),
            "defined":scene.shape(&d.name).is_some()
        }})),
        Kind::Scalar { expression, .. } => {
            let value = match scene.shape(&d.name) {
                Some(Shape::Scalar(value)) => Some(value),
                _ => None,
            };
            Some(json!({"value": value, "expression": expression.source()}))
        }
        Kind::GeometryValue { accessor, target } => {
            let value = match scene.shape(&d.name) {
                Some(Shape::Scalar(value)) => Some(value),
                _ => None,
            };
            Some(json!({"value":value,"geometryValue":{
                "accessor":accessor.as_str(),"target":items[target].id,"unit":accessor.unit()
            }}))
        }
        Kind::ExpressionPoint {
            x_expression,
            y_expression,
            ..
        } => Some(json!({
            "pointExpression":{"expressions":[x_expression.source(),y_expression.source()],
                "defined":matches!(scene.shape(&d.name),Some(Shape::Point(_)))}
        })),
        Kind::Slider { value, range, step } => Some(json!({
            "value": value, "slider":{"min":range[0],"max":range[1],"step":step}
        })),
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
        Kind::NamedFunction { expression, .. } => Some(json!({
            "function":{"parameter":"x","expression":expression.source(),
                "latex":d.kind.curve_latex(&d.name),
                "defined":scene.bound_function(&d.name).is_some()}
        })),
        Kind::Function {
            expression,
            inputs,
            domain,
        }
        | Kind::Polar {
            expression,
            inputs,
            domain,
        } => Some(
            json!({"plot":{"coordinateId":items[&inputs[0]].id,"domain":domain,
                           "expressions":[expression.source()],
                           "latex":d.kind.curve_latex(&d.name),
                           "defined":scene.shape(&d.name).is_some()}}),
        ),
        Kind::Parametric {
            x_expression,
            y_expression,
            inputs,
            domain,
        } => Some(
            json!({"plot":{"coordinateId":items[&inputs[0]].id,"domain":domain,
                           "expressions":[x_expression.source(),y_expression.source()],
                           "latex":d.kind.curve_latex(&d.name),
                           "defined":scene.shape(&d.name).is_some()}}),
        ),
        Kind::Conic {
            form,
            expressions,
            inputs,
        } => {
            let class = match scene.shape(&d.name) {
                Some(Shape::Conic(c)) => Some(c.class.name()),
                _ => None,
            };
            Some(
                json!({"plot":{"coordinateId":items[&inputs[0]].id,"form":form.name(),"class":class,
                "expressions":expressions.iter().map(|e|e.source()).collect::<Vec<_>>(),
                "latex":d.kind.curve_latex(&d.name),"defined":class.is_some()}}),
            )
        }
        Kind::Implicit { expression, inputs } => Some(
            json!({"plot":{"coordinateId":items[&inputs[0]].id,"form":"implicit",
            "expressions":[expression.source()],"latex":d.kind.curve_latex(&d.name),
            "defined":scene.shape(&d.name).is_some()}}),
        ),
        Kind::CurveLabel { inputs } => Some(json!({
            "curveLabel":{"anchorId":items[&inputs[0]].id,"curveId":items[&inputs[1]].id}
        })),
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
        let queries = d.kind.numeric_queries();
        if !queries.is_empty() {
            row["numericQueries"] = json!(queries);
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
