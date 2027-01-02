//! Token-preserving source edits: move, delete, rename and instantiate.
use super::parser::{coordinate, delimiter_at, identifier, Line};
use super::program::read;
use super::{check_source_budget, Declaration, Kind, Location};
use crate::{messages as msg, Point};
use std::collections::HashSet;
use std::ops::Range;

fn find<'a>(lines: &'a [Line], name: &str) -> Result<&'a Line, String> {
    lines
        .iter()
        .find(|line| line.declaration.name == name)
        .ok_or_else(|| msg::missing_object(name))
}

fn shift(span: &mut Range<usize>, delta: isize) {
    span.start = span.start.strict_add_signed(delta);
    span.end = span.end.strict_add_signed(delta);
}

fn replace_coordinate(source: &mut String, span: &mut Range<usize>, text: Option<&str>) -> isize {
    let Some(text) = text else { return 0 };
    let delta = text.len() as isize - span.len() as isize;
    source.replace_range(span.clone(), text);
    span.end = span.start + text.len();
    delta
}

pub fn move_point(
    source: &mut String,
    locations: &mut [Location],
    index: usize,
    decl: &mut Declaration,
    (x, y): Point,
) -> Result<bool, String> {
    let (Kind::Point(old_x, old_y), Some([first, second])) = (&decl.kind, &mut locations[index])
    else {
        return Err(msg::line(decl.line, msg::not_free(&decl.name)));
    };
    if (*old_x, *old_y) == (x, y) {
        return Ok(false);
    }
    for value in [x, y] {
        coordinate(value).map_err(|message| msg::line(decl.line, message))?;
    }

    let x_text = (*old_x != x).then(|| x.to_string());
    let y_text = (*old_y != y).then(|| y.to_string());
    let length = source.len() - first.len() - second.len()
        + x_text.as_ref().map_or(first.len(), String::len)
        + y_text.as_ref().map_or(second.len(), String::len);
    // The fast coordinate path does not recompile the source. Check its
    // final byte length before changing the text, spans or declaration.
    check_source_budget(length)?;
    // Patch right to left so both ranges refer to the original source.
    let dy = replace_coordinate(source, second, y_text.as_deref());
    let dx = replace_coordinate(source, first, x_text.as_deref());
    shift(second, dx);
    let delta = dx + dy;
    if delta != 0 {
        for [a, b] in locations[index + 1..].iter_mut().flatten() {
            shift(a, delta);
            shift(b, delta);
        }
    }
    decl.kind = Kind::Point(x, y);
    Ok(true)
}

/// Retain standalone and inline comments, including their original line endings.
pub fn remove_lines(source: &str, removed: &HashSet<usize>) -> String {
    let mut result = String::with_capacity(source.len());
    for (index, line) in source.split_inclusive('\n').enumerate() {
        if !removed.contains(&(index + 1)) {
            result.push_str(line);
        } else if let Some(comment) = delimiter_at(line, '#') {
            result.push_str(&line[..line.len() - line.trim_start().len()]);
            result.push_str(&line[comment..]);
        }
    }
    result
}

fn captures_local(kind: &Kind, from: &str, to: &str) -> bool {
    let matching_scope = matches!(
        (kind, to),
        (Kind::Parametric { .. }, "t")
            | (Kind::Polar { .. }, "theta")
            | (Kind::Function { .. }, "x")
            | (Kind::Implicit { .. }, "x" | "y")
            | (
                Kind::Region {
                    spec: crate::RegionSpec::Inequality { .. },
                    ..
                },
                "x" | "y"
            )
    );
    matching_scope
        && from != to
        && kind
            .references()
            .iter()
            .enumerate()
            .skip(1)
            .any(|(index, name)| name == from && !kind.reference_is_function(index))
}

pub fn rename(source: &str, from: &str, to: &str) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let target_decl = &find(&lines, from)?.declaration;
    let target = target_decl.line;
    if target_decl.kind.is_scalar() && matches!(to, "x" | "pi" | "e") {
        return Err(msg::line(target, msg::reserved_scalar_name()));
    }
    if matches!(target_decl.kind, Kind::NamedFunction { .. })
        && (matches!(to, "x" | "pi" | "e") || crate::numeric::Expr::builtin_name(to))
    {
        return Err(msg::line(target, msg::reserved_function_name()));
    }
    identifier(to).map_err(|message| msg::line(target, message))?;
    if from != to && lines.iter().any(|line| line.declaration.name == to) {
        return Err(msg::line(target, msg::duplicate_name(to)));
    }
    for line in &lines {
        if captures_local(&line.declaration.kind, from, to) {
            return Err(msg::line(
                line.declaration.line,
                msg::captured_curve_variable(from, to),
            ));
        }
    }
    let mut result = String::with_capacity(source.len());
    let mut start = 0;
    for line in lines {
        let count = line.declaration.kind.references().len();
        for span in std::iter::once(line.name).chain(line.arguments.into_iter().take(count)) {
            if &source[span.clone()] == from {
                result.push_str(&source[start..span.start]);
                result.push_str(to);
                start = span.end;
            }
        }
    }
    result.push_str(&source[start..]);
    Ok(result)
}

/// Replace only declaration and reference token spans, and translate free coordinates.
pub(crate) fn instantiate(
    source: &str,
    names: &std::collections::BTreeMap<String, String>,
    (dx, dy): Point,
) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let mut patches = Vec::new();
    for line in lines {
        if matches!(line.declaration.kind, Kind::NamedFunction { .. }) {
            if let Some(to) = names.get(&line.declaration.name) {
                if matches!(to.as_str(), "x" | "pi" | "e") || crate::numeric::Expr::builtin_name(to)
                {
                    return Err(msg::line(
                        line.declaration.line,
                        msg::reserved_function_name(),
                    ));
                }
            }
        }
        for from in line.declaration.kind.references().iter().skip(1) {
            if let Some(to) = names.get(from) {
                if captures_local(&line.declaration.kind, from, to) {
                    return Err(msg::line(
                        line.declaration.line,
                        msg::captured_curve_variable(from, to),
                    ));
                }
            }
        }
        let count = line.declaration.kind.references().len();
        for span in std::iter::once(line.name).chain(line.arguments.iter().take(count).cloned()) {
            let name = &source[span.clone()];
            patches.push((
                span,
                names
                    .get(name)
                    .ok_or_else(|| msg::missing_object(name))?
                    .clone(),
            ));
        }
        if let Kind::Point(x, y) = line.declaration.kind {
            for ((span, old), delta) in line.arguments.into_iter().zip([x, y]).zip([dx, dy]) {
                let value = coordinate(old + delta)?;
                if value != old {
                    patches.push((span, value.to_string()));
                }
            }
        }
    }
    patches.sort_by_key(|(span, _)| span.start);
    let mut result = source.to_owned();
    for (span, replacement) in patches.into_iter().rev() {
        result.replace_range(span, &replacement);
    }
    Ok(result)
}

/// Replace only the slider's current-value literal; step defines UI dragging,
/// not the set of valid typed real values.
pub fn set_slider(source: &str, name: &str, value: f64) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let line = find(&lines, name)?;
    let Kind::Slider {
        value: old, range, ..
    } = line.declaration.kind
    else {
        return Err(msg::line(line.declaration.line, msg::not_slider(name)));
    };
    if !value.is_finite() || !(range[0]..=range[1]).contains(&value) {
        return Err(msg::line(line.declaration.line, msg::slider_value()));
    }
    if value == old {
        return Ok(source.to_owned());
    }
    let mut result = source.to_owned();
    result.replace_range(line.edit_fields[0].clone(), &value.to_string());
    check_source_budget(result.len())?;
    Ok(result)
}

fn expression_text(text: &str, allow_calls: bool) -> Result<&str, String> {
    if text.chars().any(|ch| {
        (ch.is_control() && ch != '\t')
            || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{fdd0}' | '\u{fdd1}')
    }) {
        return Err(msg::curve_expression_line().into());
    }
    let text = text.trim();
    let expression = crate::numeric::Expr::parse_with_calls(text)?;
    if !allow_calls && !expression.call_references().is_empty() {
        return Err(msg::function_body_calls().into());
    }
    Ok(text)
}

fn set_expressions(
    source: &str,
    line: &Line,
    first: usize,
    expressions: &[&str],
    allow_calls: bool,
) -> Result<String, String> {
    let mut result = source.to_owned();
    // Tokens in edit_fields are in lexical order. Replace in reverse so
    // earlier source coordinates stay valid even when expression lengths change.
    for (span, expression) in line.edit_fields.iter().skip(first).zip(expressions).rev() {
        let expression = expression_text(expression, allow_calls)
            .map_err(|reason| msg::line(line.declaration.line, reason))?;
        if source[span.clone()] != *expression {
            result.replace_range(span.clone(), expression);
        }
    }
    check_source_budget(result.len())?;
    Ok(result)
}

/// Replace only the body of an editable scalar declaration.
pub fn set_scalar(source: &str, name: &str, expression: &str) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let line = find(&lines, name)?;
    if !matches!(line.declaration.kind, Kind::Scalar { .. }) {
        return Err(msg::line(
            line.declaration.line,
            msg::not_scalar_expression(name),
        ));
    }
    set_expressions(source, line, 0, &[expression], true)
}

/// Replace the two coordinate expressions without converting the point into
/// free coordinates. The model recompiles and validates the complete dependency DAG.
pub fn set_expression_point(
    source: &str,
    name: &str,
    expressions: &[String],
) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let line = find(&lines, name)?;
    if !matches!(line.declaration.kind, Kind::ExpressionPoint { .. }) {
        return Err(msg::line(
            line.declaration.line,
            msg::not_expression_point(name),
        ));
    }
    if expressions.len() != 2 {
        return Err(msg::line(
            line.declaration.line,
            msg::expression_point_count(),
        ));
    }
    set_expressions(
        source,
        line,
        0,
        &[expressions[0].as_str(), expressions[1].as_str()],
        true,
    )
}

/// Replace the body of a named function, retaining its fixed x parameter.
pub fn set_function(source: &str, name: &str, expression: &str) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let line = find(&lines, name)?;
    if !matches!(line.declaration.kind, Kind::NamedFunction { .. }) {
        return Err(msg::line(
            line.declaration.line,
            msg::not_named_function(name),
        ));
    }
    set_expressions(source, line, 1, &[expression], false)
}

/// Update only expression and domain argument spans. A fresh compile by the
/// editor validates dependencies and lock rules before committing the draft.
pub fn set_curve(
    source: &str,
    name: &str,
    expressions: &[String],
    domain: [f64; 2],
) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let line = find(&lines, name)?;
    let (old_domain, expected) = match &line.declaration.kind {
        Kind::Function { domain, .. } | Kind::Polar { domain, .. } => (*domain, 1),
        Kind::Parametric { domain, .. } => (*domain, 2),
        _ => {
            return Err(msg::line(
                line.declaration.line,
                msg::not_function_curve(name),
            ))
        }
    };
    let error = |reason: String| msg::line(line.declaration.line, reason);
    if expressions.len() != expected {
        return Err(error(msg::curve_expression_count(expected)));
    }
    if !domain.iter().all(|v| v.is_finite())
        || domain[0] >= domain[1]
        || !(domain[1] - domain[0]).is_finite()
    {
        return Err(error(msg::plot_domain().into()));
    }
    let mut patches = Vec::new();
    for (i, expression) in expressions.iter().enumerate() {
        let expression = expression_text(expression, true).map_err(error)?;
        let span = line.edit_fields[i + 1].clone();
        if source[span.clone()] != *expression {
            patches.push((span, expression.to_owned()));
        }
    }
    for (i, value) in domain.into_iter().enumerate() {
        if value != old_domain[i] {
            patches.push((
                line.edit_fields[expected + 1 + i].clone(),
                value.to_string(),
            ));
        }
    }
    let mut result = source.to_owned();
    for (span, value) in patches.into_iter().rev() {
        result.replace_range(span, &value);
    }
    check_source_budget(result.len())?;
    Ok(result)
}

/// Replace the existing planar curve's mathematical fields, not the coordinate
/// system or declaration type. Normal source validation enforces dependencies.
pub fn set_plane_curve(source: &str, name: &str, expressions: &[String]) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let line = find(&lines, name)?;
    let expected = match &line.declaration.kind {
        Kind::Conic { form, .. } => form.count(),
        Kind::Implicit { .. } => 1,
        _ => {
            return Err(msg::line(
                line.declaration.line,
                msg::not_function_curve(name),
            ))
        }
    };
    if expressions.len() != expected {
        return Err(msg::line(
            line.declaration.line,
            msg::curve_expression_count(expected),
        ));
    }
    let fields: Vec<_> = expressions.iter().map(String::as_str).collect();
    set_expressions(source, line, 1, &fields, true)
}

/// Replace one path RHS while preserving indentation, name, comment and identity.
pub fn set_path(source: &str, name: &str, definition: &str) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let line = find(&lines, name)?;
    if !matches!(line.declaration.kind, Kind::Path { .. }) {
        return Err(msg::line(line.declaration.line, msg::not_path(name)));
    }
    let definition = definition.trim();
    if definition.contains('#') || definition.chars().any(|c| c.is_control() && c != '\t') {
        return Err(msg::line(line.declaration.line, msg::path_syntax()));
    }
    let candidate = format!("{name}={definition}");
    let parsed = super::parser::read_line(&candidate, 0..candidate.len(), line.declaration.line)
        .map_err(|error| msg::line(line.declaration.line, error))?;
    if !matches!(parsed.declaration.kind, Kind::Path { .. }) {
        return Err(msg::line(line.declaration.line, msg::path_syntax()));
    }
    if parsed.declaration.kind == line.declaration.kind {
        return Ok(source.to_owned());
    }
    let tail = &source[line.name.end..];
    let end = tail.find('\n').unwrap_or(tail.len());
    let code = &tail[..end];
    let code = &code[..delimiter_at(code, '#').unwrap_or(code.len())];
    let after = code.find('=').expect("parsed declaration") + 1;
    let rhs = &code[after..];
    let start = line.name.end + after + rhs.len() - rhs.trim_start().len();
    let end = start + rhs.trim().len();
    let mut result = source.to_owned();
    result.replace_range(start..end, definition);
    check_source_budget(result.len())?;
    Ok(result)
}

/// Replace the region definition while retaining the object identity.
pub fn set_region(source: &str, name: &str, definition: &str) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let line = find(&lines, name)?;
    if !matches!(line.declaration.kind, Kind::Region { .. }) {
        return Err(msg::line(line.declaration.line, msg::not_region(name)));
    }
    let definition = definition.trim();
    if definition.contains('#') || definition.chars().any(|c| c.is_control() && c != '\t') {
        return Err(msg::line(line.declaration.line, msg::region_syntax()));
    }
    let candidate = format!("{name}={definition}");
    let parsed = super::parser::read_line(&candidate, 0..candidate.len(), line.declaration.line)
        .map_err(|error| msg::line(line.declaration.line, error))?;
    if !matches!(parsed.declaration.kind, Kind::Region { .. }) {
        return Err(msg::line(line.declaration.line, msg::region_syntax()));
    }
    if parsed.declaration.kind == line.declaration.kind {
        return Ok(source.to_owned());
    }
    let tail = &source[line.name.end..];
    let end = tail.find('\n').unwrap_or(tail.len());
    let code = &tail[..end];
    let code = &code[..delimiter_at(code, '#').unwrap_or(code.len())];
    let after = code.find('=').expect("parsed declaration") + 1;
    let rhs = &code[after..];
    let start = line.name.end + after + rhs.len() - rhs.trim_start().len();
    let end = start + rhs.trim().len();
    let mut result = source.to_owned();
    result.replace_range(start..end, definition);
    check_source_budget(result.len())?;
    Ok(result)
}

pub fn set_curve_operation(source: &str, name: &str, definition: &str) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let line = find(&lines, name)?;
    let Kind::CurveOperation { op, .. } = line.declaration.kind else {
        return Err(msg::line(
            line.declaration.line,
            msg::curve_operation_failed(),
        ));
    };
    let definition = definition.trim();
    if definition.contains('#') || definition.chars().any(|c| c.is_control() && c != '\t') {
        return Err(msg::line(line.declaration.line, msg::numeric_arguments()));
    }
    let candidate = format!("{name}={definition}");
    let parsed = super::parser::read_line(&candidate, 0..candidate.len(), line.declaration.line)
        .map_err(|error| msg::line(line.declaration.line, error))?;
    if !matches!(parsed.declaration.kind, Kind::CurveOperation {op:parsed,..} if parsed==op) {
        return Err(msg::line(line.declaration.line, msg::numeric_arguments()));
    }
    if parsed.declaration.kind == line.declaration.kind {
        return Ok(source.to_owned());
    }
    let tail = &source[line.name.end..];
    let end = tail.find('\n').unwrap_or(tail.len());
    let code = &tail[..end];
    let code = &code[..delimiter_at(code, '#').unwrap_or(code.len())];
    let after = code.find('=').expect("parsed declaration") + 1;
    let rhs = &code[after..];
    let start = line.name.end + after + rhs.len() - rhs.trim_start().len();
    let end = start + rhs.trim().len();
    let mut result = source.to_owned();
    result.replace_range(start..end, definition);
    check_source_budget(result.len())?;
    Ok(result)
}
