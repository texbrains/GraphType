//! Read-only formula preview from parsed math, using the normal publication renderer.
use super::decode;
use graphtype::{messages as msg, numeric::Expr, DisplayList, Edit, Editor, Format, Kind};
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
    let kind = match (request.kind.as_str(), request.expressions.as_slice()) {
        ("function", [s]) => Kind::NamedFunction {
            expression: Expr::parse(s)?,
            inputs,
        },
        ("plot", [s]) => Kind::Function {
            expression: Expr::parse_with_calls(s)?,
            inputs,
            domain,
        },
        ("parametric", [x, y]) => Kind::Parametric {
            x_expression: Expr::parse_with_calls(x)?,
            y_expression: Expr::parse_with_calls(y)?,
            inputs,
            domain,
        },
        ("polar", [s]) => Kind::Polar {
            expression: Expr::parse_with_calls(s)?,
            inputs,
            domain,
        },
        _ => return Err(msg::numeric_arguments().into()),
    };
    let latex = kind.curve_latex(&request.name).expect("constructed curve");
    // A disposable editor checks the existing formula length/nesting limits
    // and goes through precisely the same typesetter and vector writer as a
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
    let svg = list.export_region(Format::Svg, list.automatic_region(), None)?;
    Ok(json!({"svg":svg,"latex":latex}))
}
