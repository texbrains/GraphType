//! Read-only formula preview from parsed math, using the native canvas label paths.
use super::decode;
use graphtype::{messages as msg, numeric::Expr, DisplayList, Edit, Editor, Kind};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    op: String,
    kind: String,
    name: String,
    expressions: Vec<String>,
}

pub(super) fn request(value: Value, math_font: graphtype::MathFont) -> Result<Value, String> {
    let request: Request = decode(value)?;
    if request.op != "curvePreview" {
        return Err(msg::invalid_params().into());
    }
    let mut name = request.name.bytes();
    if !(1..=64).contains(&request.name.len()) {
        return Err(msg::name_length().into());
    }
    if !matches!(name.next(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_'))
        || !name.all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(msg::invalid_name(&request.name));
    }
    let domain = [0., 1.];
    let inputs = Vec::new();
    // Draft references need not exist in the scene yet. Still reject the
    // same local-parameter and named-definition syntax a committed curve uses.
    let expression = |source: &str, local: &str| -> Result<Expr, String> {
        let expression = Expr::parse_with_calls(source)?;
        if local != "x" && expression.variables().iter().any(|(name, _)| name == "x") {
            return Err(msg::local_plot_x().into());
        }
        Ok(expression)
    };
    let kind = match (request.kind.as_str(), request.expressions.as_slice()) {
        ("implicit", [value]) => Kind::Implicit {
            expression: Expr::parse_with_calls(value)?,
            inputs,
        },
        (form, values) if graphtype::ConicForm::parse(form).is_some() => {
            let form = graphtype::ConicForm::parse(form).unwrap();
            if values.len() != form.count() {
                return Err(msg::numeric_arguments().into());
            }
            Kind::Conic {
                form,
                expressions: values
                    .iter()
                    .map(|s| Expr::parse_with_calls(s))
                    .collect::<Result<Vec<_>, _>>()?,
                inputs,
            }
        }
        ("function", [s]) => {
            // A one-argument call of an unused identifier parses as a named
            // reference. Built-ins either parse without one or reject arity.
            let callable = Expr::parse_with_calls(&format!("{}(x)", request.name))
                .is_ok_and(|expr| !expr.call_references().is_empty());
            if matches!(request.name.as_str(), "x" | "pi" | "e") || !callable {
                return Err(msg::reserved_function_name().into());
            }
            let expression = expression(s, "x")?;
            if !expression.call_references().is_empty() {
                return Err(msg::function_body_calls().into());
            }
            Kind::NamedFunction { expression, inputs }
        }
        ("plot", [s]) => Kind::Function {
            expression: expression(s, "x")?,
            inputs,
            domain,
        },
        ("parametric", [x, y]) => Kind::Parametric {
            x_expression: expression(x, "t")?,
            y_expression: expression(y, "t")?,
            inputs,
            domain,
        },
        ("polar", [s]) => Kind::Polar {
            expression: expression(s, "theta")?,
            inputs,
            domain,
        },
        _ => return Err(msg::numeric_arguments().into()),
    };
    let latex = kind.curve_latex(&request.name).expect("constructed curve");
    // A disposable editor checks the existing formula length/nesting limits
    // and goes through precisely the same typesetter and retained graphic as a
    // normal standalone label. The open drawing, revision and frame stay untouched.
    let source = format!("P=(0,0)\nL=formula(P,{})", json!(latex));
    let mut editor = Editor::default();
    let list = editor.edit(
        vec![
            Edit::Apply { source },
            Edit::MathFont { font: math_font },
            Edit::Visibility {
                name: "P".into(),
                visible: false,
            },
        ],
        true,
        |draft, _| DisplayList::build_workspace(draft, None),
    )?;
    let graphic = list
        .nodes
        .values()
        .find(|node| node.name() == "L" && node.layer == 3)
        .ok_or_else(|| msg::empty_formula().to_owned())?;
    let [left, top, right, bottom] = graphic.paint_bounds();
    let (x, y) = graphic.offset;
    // Paint::Label already serializes numerical M/L/Q/C/Z opcodes and colors
    // relative to the graphic origin, exactly as the canvas consumes them.
    let bounds = [left - x, top - y, right - x, bottom - y];
    Ok(json!({"body":graphic.body(),"bounds":bounds,"latex":latex}))
}
