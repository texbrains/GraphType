//! Parse one source declaration and retain its editable token spans.
use super::{Declaration, GeometryAccessor, Kind, MAX_LEGEND_ROWS};
use crate::messages as msg;
use std::ops::Range;

pub(super) struct Line {
    pub(super) declaration: Declaration,
    pub(super) name: Range<usize>,
    pub(super) arguments: Vec<Range<usize>>,
    pub(super) edit_fields: Vec<Range<usize>>,
}

pub(super) fn identifier(text: &str) -> Result<(), String> {
    if !(1..=64).contains(&text.len()) {
        return Err(msg::name_length().into());
    }
    let mut bytes = text.bytes();
    if matches!(bytes.next(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_'))
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        Ok(())
    } else {
        Err(msg::invalid_name(text))
    }
}

pub(crate) fn coordinate(value: f64) -> Result<f64, String> {
    if value.abs() <= 10_000.0 {
        Ok(value)
    } else {
        Err(msg::coordinate_range().into())
    }
}

// Quoted JSON strings can contain commas, parentheses and '#'.
pub(super) fn delimiter_at(text: &str, delimiter: char) -> Option<usize> {
    let mut chars = text.char_indices();
    let mut quoted = false;
    while let Some((i, ch)) = chars.next() {
        match ch {
            '\\' if quoted => {
                chars.next();
            }
            '"' => quoted = !quoted,
            _ if !quoted && ch == delimiter => return Some(i),
            _ => {}
        }
    }
    None
}

pub(super) fn formula_text(token: &str) -> Result<String, String> {
    let latex: String = serde_json::from_str(token).map_err(|_| msg::formula_string())?;
    validate_formula(&latex)?;
    Ok(latex)
}

// The typesetter also accepts partial editor input. Both inline and standalone
// formulas need complete groups and bounded nesting before recursive layout.
pub(crate) fn validate_formula(latex: &str) -> Result<(), String> {
    if latex.trim().is_empty() || latex.len() > 1024 || latex.chars().any(char::is_control) {
        return Err(msg::formula_length().into());
    }
    let mut chars = latex.chars();
    let mut depth = 0;
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                chars.next();
            }
            '{' if depth == 32 => return Err(msg::formula_depth().into()),
            '{' => depth += 1,
            '}' if depth == 0 => return Err(msg::formula_groups().into()),
            '}' => depth -= 1,
            _ => {}
        }
    }
    if depth != 0 {
        return Err(msg::formula_groups().into());
    }
    Ok(())
}

// Only retain source spans of actual references. A quoted legend entry may
// contain commas, a reference's name, or a literal '#'.
fn legend(source: &str, arguments: &mut Vec<Range<usize>>) -> Result<Kind, String> {
    let mut rest = arguments.pop().expect("legend entries");
    let mut rows = Vec::new();
    loop {
        if rows.len() == MAX_LEGEND_ROWS {
            return Err(msg::legend_budget(MAX_LEGEND_ROWS));
        }
        let comma = delimiter_at(&source[rest.clone()], ',').ok_or_else(msg::legend_pairs)?;
        let name = &source[rest.start..rest.start + comma];
        let first = rest.start + name.len() - name.trim_start().len();
        arguments.push(first..first + name.trim().len());
        rest.start += comma + 1;
        let text = &source[rest.clone()];
        let end = delimiter_at(text, ',').unwrap_or(text.len());
        rows.push(crate::text::Block::parse(
            text[..end].trim(),
            std::iter::empty(),
        )?);
        if end == text.len() {
            break;
        }
        rest.start += end + 1;
    }
    let inputs = arguments
        .iter()
        .map(|span| {
            let name = &source[span.clone()];
            identifier(name)?;
            Ok::<_, String>(name.to_owned())
        })
        .collect::<Result<_, _>>()?;
    Ok(Kind::Legend { inputs, rows })
}

/// Split only the new numeric declarations at outer-level commas. Expression
/// parentheses are part of the operand, not the end of the declaration.
fn numeric_arguments(source: &str, range: Range<usize>) -> Result<Vec<Range<usize>>, String> {
    arguments_with_limit(source, range, 7, msg::numeric_arguments)
}
fn arguments_with_limit(
    source: &str,
    range: Range<usize>,
    maximum: usize,
    error: fn() -> &'static str,
) -> Result<Vec<Range<usize>>, String> {
    let mut parts = Vec::new();
    let mut start = range.start;
    let mut depth = 0usize;
    let span = |a: usize, b: usize| {
        let text = &source[a..b];
        let left = b - text.trim_start().len();
        left..left + text.trim().len()
    };
    for (at, ch) in source[range.clone()].char_indices() {
        let at = range.start + at;
        match ch {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ',' | ')' if depth == 0 => {
                parts.push(span(start, at));
                if parts.len() > maximum {
                    return Err(error().into());
                }
                if ch == ')' {
                    if !source[at + 1..range.end].trim().is_empty() {
                        return Err(msg::trailing_text().into());
                    }
                    return Ok(parts);
                }
                start = at + 1;
            }
            _ => {}
        }
    }
    Err(msg::missing(')'))
}

fn region_construction(
    source: &str,
    range: Range<usize>,
    function: &str,
) -> Result<NumericParts, String> {
    use crate::{RegionOp, RegionSpec, Relation, MAX_REGION_INPUTS};
    let parts = arguments_with_limit(source, range, MAX_REGION_INPUTS, msg::region_syntax)?;
    let mut arguments = Vec::new();
    let mut inputs = Vec::new();
    let spec = if function == "inequality" {
        if parts.len() != 3 {
            return Err(msg::region_syntax().into());
        }
        identifier(&source[parts[0].clone()])?;
        inputs.push(source[parts[0].clone()].to_owned());
        arguments.push(parts[0].clone());
        let expression = crate::numeric::Expr::parse_with_calls(&source[parts[1].clone()])?;
        for (name, span, _) in expression.plane_references() {
            identifier(name)?;
            inputs.push(name.to_owned());
            arguments.push(parts[1].start + span.start..parts[1].start + span.end);
        }
        let relation = Relation::parse(&source[parts[2].clone()]).ok_or_else(msg::region_syntax)?;
        RegionSpec::Inequality {
            expression,
            relation,
        }
    } else {
        let op = RegionOp::parse(function).ok_or_else(msg::region_syntax)?;
        if !op.accepts(parts.len()) {
            return Err(msg::region_syntax().into());
        }
        for p in &parts {
            identifier(&source[p.clone()])?;
            inputs.push(source[p.clone()].to_owned());
            arguments.push(p.clone());
        }
        RegionSpec::Boolean(op)
    };
    Ok(NumericParts {
        kind: Kind::Region { spec, inputs },
        arguments,
        edit_fields: parts,
    })
}

fn path_construction(
    source: &str,
    range: Range<usize>,
    function: &str,
) -> Result<NumericParts, String> {
    use crate::{PathSpec, PathVerb, MAX_PATH_SEGMENTS};
    let parts = arguments_with_limit(source, range, MAX_PATH_SEGMENTS + 2, msg::path_syntax)?;
    let mut references = Vec::new();
    let mut verbs = Vec::new();
    let mut closed = function == "polygon";
    let first = parts.first().ok_or_else(msg::path_syntax)?;
    identifier(&source[first.clone()])?;
    references.push(first.clone());
    if function == "path" {
        for (index, span) in parts.iter().enumerate().skip(1) {
            let token = &source[span.clone()];
            if token == "close" && index + 1 == parts.len() {
                closed = true;
                continue;
            }
            let open = token.find('(').ok_or_else(msg::path_syntax)?;
            let verb = match token[..open].trim() {
                "line" => PathVerb::Line,
                "quad" => PathVerb::Quad,
                "cubic" => PathVerb::Cubic,
                _ => return Err(msg::path_syntax().into()),
            };
            let args = arguments_with_limit(
                source,
                span.start + open + 1..span.end,
                verb.arity(),
                msg::path_syntax,
            )?;
            if args.len() != verb.arity() {
                return Err(msg::path_syntax().into());
            }
            for arg in args {
                identifier(&source[arg.clone()])?;
                references.push(arg);
            }
            verbs.push(verb);
        }
    } else if function == "bezier" {
        let verb = match parts.len() {
            3 => PathVerb::Quad,
            4 => PathVerb::Cubic,
            _ => return Err(msg::path_syntax().into()),
        };
        verbs.push(verb);
        for span in parts.iter().skip(1) {
            identifier(&source[span.clone()])?;
            references.push(span.clone());
        }
    } else {
        if function == "polygon" && parts.len() < 3 {
            return Err(msg::path_syntax().into());
        }
        for span in parts.iter().skip(1) {
            identifier(&source[span.clone()])?;
            references.push(span.clone());
            verbs.push(PathVerb::Line);
        }
    }
    let spec = PathSpec { verbs, closed };
    if !spec.valid() {
        return Err(msg::path_syntax().into());
    }
    let inputs = references
        .iter()
        .map(|s| source[s.clone()].to_owned())
        .collect();
    Ok(NumericParts {
        kind: Kind::Path { spec, inputs },
        arguments: references,
        edit_fields: parts,
    })
}

struct NumericParts {
    kind: Kind,
    arguments: Vec<Range<usize>>,
    edit_fields: Vec<Range<usize>>,
}

/// Store just the lexical reference token spans, not expressions or literals.
/// This lets existing rename/copy/paste/import rewrite every actual symbol once
/// without touching function names, constants, comments or the plot-local x.
fn numeric_construction(
    source: &str,
    name: Range<usize>,
    range: Range<usize>,
    function: &str,
) -> Result<NumericParts, String> {
    let parts = numeric_arguments(source, range)?;
    let accessor = GeometryAccessor::parse(function);
    let required = match function {
        "scalar" => 1,
        "point" | "function" => 2,
        _ if accessor.is_some() => 1,
        "coords" => 7,
        "slider" | "plot" | "polar" => 4,
        "parametric" => 5,
        "implicit" => 2,
        _ if crate::plot::ConicForm::parse(function).is_some() => {
            crate::plot::ConicForm::parse(function).unwrap().count() + 1
        }
        _ => unreachable!(),
    };
    if parts.len() != required || parts.iter().any(|p| p.is_empty()) {
        return Err(msg::numeric_arguments().into());
    }
    let token = |i: usize| &source[parts[i].clone()];
    let number = |i| token(i).parse::<f64>().ok().filter(|x| x.is_finite());
    let range = |i| {
        let r = [number(i)?, number(i + 1)?];
        (r[0] < r[1] && (r[1] - r[0]).is_finite()).then_some(r)
    };
    if function == "implicit" || crate::plot::ConicForm::parse(function).is_some() {
        identifier(token(0))?;
        let mut inputs = vec![token(0).to_owned()];
        let mut spans = vec![parts[0].clone()];
        let mut expressions = Vec::new();
        for expr_span in parts.iter().skip(1) {
            let expression = crate::numeric::Expr::parse_with_calls(&source[expr_span.clone()])?;
            for (name, span, call) in expression.references(None) {
                if function == "implicit" && !call && matches!(name, "x" | "y") {
                    continue;
                }
                if name == "x" && !call {
                    return Err(msg::local_plot_x().into());
                }
                identifier(name)?;
                inputs.push(name.to_owned());
                spans.push(expr_span.start + span.start..expr_span.start + span.end);
            }
            expressions.push(expression);
        }
        let kind = if let Some(form) = crate::plot::ConicForm::parse(function) {
            Kind::Conic {
                form,
                expressions,
                inputs,
            }
        } else {
            Kind::Implicit {
                expression: expressions.pop().expect("one field"),
                inputs,
            }
        };
        return Ok(NumericParts {
            kind,
            arguments: spans,
            edit_fields: parts,
        });
    }
    if function == "coords" {
        let origin = token(0);
        identifier(origin)?;
        let invalid = || msg::coordinate_system_range().to_owned();
        let x_range = range(1).ok_or_else(invalid)?;
        let y_range = range(3).ok_or_else(invalid)?;
        let scale = [
            number(5).ok_or_else(invalid)?,
            number(6).ok_or_else(invalid)?,
        ];
        if crate::plot::CoordinateSystem::new((0., 0.), x_range, y_range, scale).is_none() {
            return Err(invalid());
        }
        return Ok(NumericParts {
            kind: Kind::Coordinates {
                origin: origin.into(),
                x_range,
                y_range,
                scale,
            },
            arguments: vec![parts[0].clone()],
            edit_fields: parts,
        });
    }
    if (matches!(function, "scalar" | "slider") || accessor.is_some())
        && matches!(&source[name.clone()], "x" | "pi" | "e")
    {
        return Err(msg::reserved_scalar_name().into());
    }
    if let Some(accessor) = accessor {
        let target = token(0);
        identifier(target)?;
        return Ok(NumericParts {
            kind: Kind::GeometryValue {
                accessor,
                target: target.into(),
            },
            arguments: vec![parts[0].clone()],
            edit_fields: parts,
        });
    }
    if function == "slider" {
        let invalid = || msg::slider_range().to_owned();
        let value = number(0).ok_or_else(invalid)?;
        let range = range(1).ok_or_else(invalid)?;
        let step = number(3).ok_or_else(invalid)?;
        if !((range[0]..=range[1]).contains(&value) && step > 0. && step <= range[1] - range[0]) {
            return Err(invalid());
        }
        return Ok(NumericParts {
            kind: Kind::Slider { value, range, step },
            arguments: Vec::new(),
            edit_fields: parts,
        });
    }
    if function == "function" {
        if matches!(&source[name.clone()], "x" | "pi" | "e")
            || crate::numeric::Expr::builtin_name(&source[name])
        {
            return Err(msg::reserved_function_name().into());
        }
        if token(0) != "x" {
            return Err(msg::function_parameter().into());
        }
    }
    let local = match function {
        "plot" | "function" => Some("x"),
        "parametric" => Some("t"),
        "polar" => Some("theta"),
        _ => None,
    };
    let mut inputs = Vec::new();
    let mut spans = Vec::new();
    if local.is_some() && function != "function" {
        identifier(token(0))?;
        inputs.push(token(0).to_owned());
        spans.push(parts[0].clone());
    }
    let mut parse = |i: usize| -> Result<crate::numeric::Expr, String> {
        let expr_span = parts[i].clone();
        let expression = crate::numeric::Expr::parse_with_calls(&source[expr_span.clone()])?;
        if function == "function" && !expression.call_references().is_empty() {
            return Err(msg::function_body_calls().into());
        }
        for (name, span, call) in expression.references(local) {
            if name == "x" && !call {
                return Err(msg::local_plot_x().into());
            }
            identifier(name)?;
            inputs.push(name.to_owned());
            spans.push(expr_span.start + span.start..expr_span.start + span.end);
        }
        Ok(expression)
    };
    let expression = parse(usize::from(local.is_some()))?;
    let kind = match function {
        "plot" => Kind::Function {
            expression,
            inputs,
            domain: range(2).ok_or_else(|| msg::plot_domain().to_owned())?,
        },
        "parametric" => {
            let y_expression = parse(2)?;
            Kind::Parametric {
                x_expression: expression,
                y_expression,
                inputs,
                domain: range(3).ok_or_else(|| msg::plot_domain().to_owned())?,
            }
        }
        "polar" => Kind::Polar {
            expression,
            inputs,
            domain: range(2).ok_or_else(|| msg::plot_domain().to_owned())?,
        },
        "function" => Kind::NamedFunction { expression, inputs },
        "point" => {
            let y_expression = parse(1)?;
            Kind::ExpressionPoint {
                x_expression: expression,
                y_expression,
                inputs,
            }
        }
        _ => Kind::Scalar { expression, inputs },
    };
    Ok(NumericParts {
        kind,
        arguments: spans,
        edit_fields: parts,
    })
}

pub(super) fn read_line(source: &str, code: Range<usize>, number: usize) -> Result<Line, String> {
    let mut start = code.start;
    let mut take = |delimiter: char| {
        let end = start
            + delimiter_at(&source[start..code.end], delimiter)
                .ok_or_else(|| msg::missing(delimiter))?;
        let token = &source[start..end];
        let left = end - token.trim_start().len();
        start = end + delimiter.len_utf8();
        Ok::<_, String>(left..left + token.trim().len())
    };
    let name = take('=')?;
    identifier(&source[name.clone()])?;
    let function = &source[take('(')?];
    if let Some(op) = crate::CurveOp::parse(function) {
        let parts = numeric_arguments(source, start..code.end)?;
        if parts.len() != op.operands() + op.parameters() || parts.iter().any(|s| s.is_empty()) {
            return Err(msg::numeric_arguments().into());
        }
        let mut inputs = Vec::new();
        let mut arguments = Vec::new();
        let mut parameters = Vec::new();
        for part in parts.iter().take(op.operands()) {
            let token = &source[part.clone()];
            identifier(token)?;
            inputs.push(token.to_owned());
            arguments.push(part.clone());
        }
        for part in parts.iter().skip(op.operands()) {
            let e = crate::numeric::Expr::parse_with_calls(&source[part.clone()])?;
            for (name, span, _) in e.references(None) {
                identifier(name)?;
                inputs.push(name.to_owned());
                arguments.push(part.start + span.start..part.start + span.end);
            }
            parameters.push(e);
        }
        return Ok(Line {
            declaration: Declaration {
                name: source[name.clone()].into(),
                kind: Kind::CurveOperation {
                    op,
                    parameters,
                    inputs,
                },
                line: number,
            },
            name,
            arguments,
            edit_fields: parts,
        });
    }
    if function == "inequality" || crate::RegionOp::parse(function).is_some() {
        let NumericParts {
            kind,
            arguments,
            edit_fields,
        } = region_construction(source, start..code.end, function)?;
        return Ok(Line {
            declaration: Declaration {
                name: source[name.clone()].into(),
                kind,
                line: number,
            },
            name,
            arguments,
            edit_fields,
        });
    }
    if matches!(function, "path" | "polyline" | "polygon" | "bezier") {
        let NumericParts {
            kind,
            arguments,
            edit_fields,
        } = path_construction(source, start..code.end, function)?;
        return Ok(Line {
            declaration: Declaration {
                name: source[name.clone()].into(),
                kind,
                line: number,
            },
            name,
            arguments,
            edit_fields,
        });
    }
    if matches!(
        function,
        "scalar"
            | "coords"
            | "plot"
            | "slider"
            | "parametric"
            | "polar"
            | "point"
            | "function"
            | "implicit"
            | "conic"
            | "ellipse"
            | "hyperbola"
            | "parabola"
    ) || GeometryAccessor::parse(function).is_some()
    {
        let NumericParts {
            kind,
            arguments,
            edit_fields,
        } = numeric_construction(source, name.clone(), start..code.end, function)?;
        return Ok(Line {
            declaration: Declaration {
                name: source[name.clone()].into(),
                kind,
                line: number,
            },
            name,
            arguments,
            edit_fields,
        });
    }
    // Keep references first for renaming. A legend separates its captions below.
    let required = match function {
        "ticks" | "parallelmark" | "measure" | "center" => 1,
        "axis" => 5,
        "triangle" | "incircle" | "circumcircle" | "angle" | "rightangle" | "bisector"
        | "common" => 3,
        _ => 2,
    };
    let mut arguments = Vec::with_capacity(required);
    for _ in 1..required {
        arguments.push(take(',')?);
    }
    let mut last = take(')')?;
    if !source[start..code.end].trim().is_empty() {
        return Err(msg::trailing_text().into());
    }
    let mut choice = 1;
    let mark = matches!(function, "ticks" | "parallelmark");
    if mark || matches!(function, "intersect" | "tangent" | "linebisector") {
        let input = &source[last.clone()];
        if let Some((reference, number)) = input.split_once(',') {
            last.end = last.start + reference.trim_end().len();
            choice = match number.trim() {
                "1" => 1,
                "2" => 2,
                "3" if mark => 3,
                _ if mark => return Err(msg::mark_count().into()),
                _ => return Err(msg::branch_number().into()),
            };
        }
    }
    arguments.push(last);
    let arg = |i: usize| &source[arguments[i].clone()];
    let kind = if function.is_empty() {
        let value =
            |text: &str| coordinate(text.parse().map_err(|_| msg::invalid_coordinate(text))?);
        Kind::Point(value(arg(0))?, value(arg(1))?)
    } else if function == "legend" {
        legend(source, &mut arguments)?
    } else if function == "formula" {
        identifier(arg(0))?;
        Kind::Formula {
            anchor: arg(0).into(),
            latex: formula_text(arg(1))?,
        }
    } else if function == "text" {
        identifier(arg(0))?;
        let args = arg(1);
        let (literal, options) = args.split_at(delimiter_at(args, ',').unwrap_or(args.len()));
        Kind::Text {
            anchor: arg(0).into(),
            block: crate::text::Block::parse(literal, options.split(',').skip(1).map(str::trim))?,
        }
    } else {
        let reference = |index| {
            let name = arg(index);
            identifier(name)?;
            Ok::<_, String>(name.to_owned())
        };
        let pair = || Ok::<_, String>([reference(0)?, reference(1)?]);
        let triple = || Ok::<_, String>([reference(0)?, reference(1)?, reference(2)?]);
        match function {
            "axis" => {
                let number = |i| arg(i).parse::<f64>().map_err(|_| msg::axis_range());
                let range = [number(2)?, number(3)?];
                let span = range[1] - range[0];
                if !span.is_finite() || span == 0. {
                    return Err(msg::axis_range().into());
                }
                Kind::Axis {
                    ends: pair()?,
                    range,
                    title: crate::text::Block::parse(arg(4), std::iter::empty())?,
                }
            }
            "segment" => Kind::Segment(pair()?),
            "curvelabel" => Kind::CurveLabel { inputs: pair()? },
            "measure" => Kind::Measure(reference(0)?),
            "arrow" => Kind::Arrow(pair()?),
            "midpoint" => Kind::Midpoint(pair()?),
            "center" => Kind::Center(reference(0)?),
            "circle" => Kind::Circle(pair()?),
            "line" => Kind::Line(pair()?),
            "intersect" => Kind::Intersect(pair()?, choice),
            "common" => Kind::Common(triple()?),
            "foot" => Kind::Foot(pair()?),
            "parallel" => Kind::Parallel(pair()?),
            "perpendicular" => Kind::Perpendicular(pair()?),
            "bisector" => Kind::Bisector(triple()?),
            "linebisector" => Kind::LineBisector(pair()?, choice),
            "tangent" => Kind::Tangent(pair()?, choice),
            "angle" => Kind::Angle(triple()?),
            "rightangle" => Kind::RightAngle(triple()?),
            "ticks" => Kind::Ticks(reference(0)?, choice),
            "parallelmark" => Kind::ParallelMark(reference(0)?, choice),
            "triangle" => Kind::Triangle(triple()?),
            "incircle" => Kind::Incircle(triple()?),
            "circumcircle" => Kind::Circumcircle(triple()?),
            _ => return Err(msg::unknown_construction(function)),
        }
    };
    Ok(Line {
        declaration: Declaration {
            name: source[name.clone()].into(),
            kind,
            line: number,
        },
        name,
        arguments,
        edit_fields: Vec::new(),
    })
}
