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
    );
    matching_scope && from != to && kind.references().iter().skip(1).any(|name| name == from)
}

pub fn rename(source: &str, from: &str, to: &str) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let target_decl = &find(&lines, from)?.declaration;
    let target = target_decl.line;
    if matches!(target_decl.kind, Kind::Scalar { .. } | Kind::Slider { .. })
        && matches!(to, "x" | "pi" | "e")
    {
        return Err(msg::line(target, msg::reserved_scalar_name()));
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
        if expression.chars().any(|ch| {
            (ch.is_control() && ch != '\t')
                || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{fdd0}' | '\u{fdd1}')
        }) {
            return Err(error(msg::curve_expression_line().into()));
        }
        let expression = expression.trim();
        crate::numeric::Expr::parse(expression).map_err(error)?;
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
