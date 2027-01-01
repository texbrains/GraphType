//! Line-based geometry declarations. Edits target token spans in the original UTF-8 text.

use crate::{messages as msg, Point};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

// Declaration count, input size and dependency fan-out are separate budgets.
// Sampling/instancing will need their own resource limits rather than declarations.
pub(crate) const MAX_DECLARATIONS: usize = 2048;
const MAX_SOURCE_BYTES: usize = 8 * 1024 * 1024;
const MAX_REFERENCES: usize = 16_384;
const MAX_LEGEND_ROWS: usize = 256;
const MAX_COORDINATE_SYSTEMS: usize = 64;
const MAX_NUMERIC_NODES: usize = 131_072;

#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub name: String,
    pub kind: Kind,
    /// One-based source line, including blank lines and comments.
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Point(f64, f64),
    Scalar {
        expression: crate::numeric::Expr,
        inputs: Vec<String>,
    },
    Coordinates {
        origin: String,
        x_range: [f64; 2],
        y_range: [f64; 2],
        scale: [f64; 2],
    },
    Function {
        expression: crate::numeric::Expr,
        inputs: Vec<String>,
        domain: [f64; 2],
    },
    Segment([String; 2]),
    Axis {
        ends: [String; 2],
        range: [f64; 2],
        title: crate::text::Block,
    },
    Legend {
        inputs: Vec<String>,
        rows: Vec<crate::text::Block>,
    },
    Arrow([String; 2]),
    Measure(String),
    Formula {
        anchor: String,
        latex: String,
    },
    Text {
        anchor: String,
        block: crate::text::Block,
    },
    Midpoint([String; 2]),
    Circle([String; 2]),
    Line([String; 2]),
    Intersect([String; 2], u8),
    Common([String; 3]),
    Foot([String; 2]),
    Parallel([String; 2]),
    Perpendicular([String; 2]),
    Bisector([String; 3]),
    LineBisector([String; 2], u8),
    Tangent([String; 2], u8),
    Angle([String; 3]),
    RightAngle([String; 3]),
    Ticks(String, u8),
    ParallelMark(String, u8),
    Triangle([String; 3]),
    Incircle([String; 3]),
    Circumcircle([String; 3]),
}

impl Kind {
    pub fn references(&self) -> &[String] {
        match self {
            Self::Point(..) => &[],
            Self::Axis { ends, .. } => ends,
            Self::Legend { inputs, .. }
            | Self::Scalar { inputs, .. }
            | Self::Function { inputs, .. } => inputs,
            Self::Coordinates { origin, .. } => std::slice::from_ref(origin),
            Self::Segment(p)
            | Self::Arrow(p)
            | Self::Midpoint(p)
            | Self::Circle(p)
            | Self::Line(p)
            | Self::LineBisector(p, _)
            | Self::Intersect(p, _)
            | Self::Foot(p)
            | Self::Parallel(p)
            | Self::Perpendicular(p)
            | Self::Tangent(p, _) => p,
            Self::Measure(anchor)
            | Self::Formula { anchor, .. }
            | Self::Text { anchor, .. }
            | Self::Ticks(anchor, _)
            | Self::ParallelMark(anchor, _) => std::slice::from_ref(anchor),
            Self::Common(p)
            | Self::Triangle(p)
            | Self::Incircle(p)
            | Self::Circumcircle(p)
            | Self::Bisector(p)
            | Self::Angle(p)
            | Self::RightAngle(p) => p,
        }
    }

    pub fn is_point(&self) -> bool {
        matches!(
            self,
            Self::Point(..)
                | Self::Midpoint(_)
                | Self::Intersect(..)
                | Self::Common(_)
                | Self::Foot(_)
        )
    }

    fn check_input(&self, index: usize, name: &str, target: &Self) -> Result<(), String> {
        let finite = matches!(target, Self::Segment(_) | Self::Arrow(_));
        let linear = finite
            || matches!(
                target,
                Self::Line(_)
                    | Self::Parallel(_)
                    | Self::Perpendicular(_)
                    | Self::Bisector(_)
                    | Self::LineBisector(..)
                    | Self::Tangent(..)
            );
        let circle = matches!(
            target,
            Self::Circle(_) | Self::Incircle(_) | Self::Circumcircle(_)
        );
        match (self, index) {
            (Self::Legend { .. }, 1..) => {} // Swatches reference appearance, not geometry.
            (Self::Coordinates { .. }, _) => {
                if !matches!(target, Self::Point(..)) {
                    return Err(msg::not_free(name));
                }
            }
            (Self::Function { .. }, 0) => {
                if !matches!(target, Self::Coordinates { .. }) {
                    return Err(msg::not_coordinate_system(name));
                }
            }
            (Self::Scalar { .. }, _) | (Self::Function { .. }, 1..) => {
                if !matches!(target, Self::Scalar { .. }) {
                    return Err(msg::not_scalar(name));
                }
            }
            (Self::Measure(_), _) => {
                if target.quantity().is_none() {
                    return Err(msg::not_measurable(name));
                }
            }
            (Self::Text { .. } | Self::Formula { .. }, _) => {
                if !target.is_point() && !finite {
                    return Err(msg::invalid_anchor(name));
                }
            }
            (Self::Ticks(..) | Self::ParallelMark(..), _) => {
                if !finite {
                    return Err(msg::not_segment(name));
                }
            }
            (Self::Foot(_) | Self::Parallel(_) | Self::Perpendicular(_), 1)
            | (Self::LineBisector(..), _) => {
                if !linear {
                    return Err(msg::not_linear(name));
                }
            }
            (Self::Intersect(..) | Self::Common(_), _) => {
                if !linear && !circle {
                    return Err(msg::not_curve(name));
                }
            }
            (Self::Tangent(..), 1) => {
                if !circle {
                    return Err(msg::not_circle(name));
                }
            }
            _ if !target.is_point() => return Err(msg::not_point(name)),
            _ => {}
        }
        Ok(())
    }
}

struct Line {
    declaration: Declaration,
    name: Range<usize>,
    arguments: Vec<Range<usize>>,
}

fn identifier(text: &str) -> Result<(), String> {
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

fn coordinate(value: f64) -> Result<f64, String> {
    if value.abs() <= 10_000.0 {
        Ok(value)
    } else {
        Err(msg::coordinate_range().into())
    }
}

// Quoted JSON strings can contain commas, parentheses and '#'.
fn delimiter_at(text: &str, delimiter: char) -> Option<usize> {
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

fn formula_text(token: &str) -> Result<String, String> {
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
                if parts.len() > 7 {
                    return Err(msg::numeric_arguments().into());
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

/// Store just the lexical reference token spans, not expressions or literals.
/// This lets existing rename/copy/paste/import rewrite every actual symbol once
/// without touching function names, constants, comments or the plot-local x.
fn numeric_construction(
    source: &str,
    name: Range<usize>,
    range: Range<usize>,
    function: &str,
) -> Result<(Kind, Vec<Range<usize>>), String> {
    let parts = numeric_arguments(source, range)?;
    let required = match function {
        "scalar" => 1,
        "coords" => 7,
        "plot" => 4,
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
        return Ok((
            Kind::Coordinates {
                origin: origin.into(),
                x_range,
                y_range,
                scale,
            },
            vec![parts[0].clone()],
        ));
    }
    let plot = function == "plot";
    if !plot && matches!(&source[name], "x" | "pi" | "e") {
        return Err(msg::reserved_scalar_name().into());
    }
    let expr_span = parts[usize::from(plot)].clone();
    let expression = crate::numeric::Expr::parse(&source[expr_span.clone()])?;
    let mut inputs = Vec::new();
    let mut spans = Vec::new();
    if plot {
        identifier(token(0))?;
        inputs.push(token(0).to_owned());
        spans.push(parts[0].clone());
    }
    for (variable, span) in expression.variables() {
        if variable == "x" {
            if plot {
                continue;
            }
            return Err(msg::local_plot_x().into());
        }
        identifier(variable)?;
        inputs.push(variable.clone());
        spans.push(expr_span.start + span.start..expr_span.start + span.end);
    }
    let kind = if plot {
        Kind::Function {
            expression,
            inputs,
            domain: range(2).ok_or_else(|| msg::plot_domain().to_owned())?,
        }
    } else {
        Kind::Scalar { expression, inputs }
    };
    Ok((kind, spans))
}

fn read_line(source: &str, code: Range<usize>, number: usize) -> Result<Line, String> {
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
    if matches!(function, "scalar" | "coords" | "plot") {
        let (kind, arguments) =
            numeric_construction(source, name.clone(), start..code.end, function)?;
        return Ok(Line {
            declaration: Declaration {
                name: source[name.clone()].into(),
                kind,
                line: number,
            },
            name,
            arguments,
        });
    }
    // Keep references first for renaming. A legend separates its captions below.
    let required = match function {
        "ticks" | "parallelmark" | "measure" => 1,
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
            "measure" => Kind::Measure(reference(0)?),
            "arrow" => Kind::Arrow(pair()?),
            "midpoint" => Kind::Midpoint(pair()?),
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
    })
}

#[derive(Clone, Copy)]
enum Visit {
    New,
    Active(usize),
    Done,
}

/// Iterative depth-first postorder. A long forward-reference chain must not
/// exhaust the thread stack. The active stack index also makes cycle checks
/// constant-time, while retaining the original diagnostic path and order.
fn resolve(lines: &[Line], names: &HashMap<&str, usize>) -> Result<Vec<usize>, String> {
    let mut states = vec![Visit::New; lines.len()];
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut order = Vec::with_capacity(lines.len());
    for index in 0..lines.len() {
        if matches!(states[index], Visit::Done) {
            continue;
        }
        states[index] = Visit::Active(0);
        stack.push((index, 0));
        while let Some(&(current, slot)) = stack.last() {
            let decl = &lines[current].declaration;
            let Some(name) = decl.kind.references().get(slot) else {
                stack.pop();
                states[current] = Visit::Done;
                order.push(current);
                continue;
            };
            stack.last_mut().unwrap().1 += 1;
            let Some(&next) = names.get(name.as_str()) else {
                return Err(msg::line(decl.line, msg::undefined(name)));
            };
            if let Visit::Active(first) = states[next] {
                let cycle = stack[first..]
                    .iter()
                    .map(|&(i, _)| lines[i].declaration.name.as_str())
                    .chain(std::iter::once(lines[next].declaration.name.as_str()))
                    .collect::<Vec<_>>()
                    .join(" -> ");
                return Err(msg::line(decl.line, msg::cycle(cycle)));
            }
            decl.kind
                .check_input(slot, name, &lines[next].declaration.kind)
                .map_err(|message| msg::line(decl.line, message))?;
            if matches!(states[next], Visit::New) {
                states[next] = Visit::Active(stack.len());
                stack.push((next, 0));
            }
        }
    }
    Ok(order)
}

/// The committed source must remain within the editor's UTF-8 budget.
pub(crate) fn check_source_budget(bytes: usize) -> Result<(), String> {
    if bytes > MAX_SOURCE_BYTES {
        Err(msg::source_budget(MAX_SOURCE_BYTES))
    } else {
        Ok(())
    }
}

/// LF and ordinary CRLF represent the same logical line break in the editor.
/// Preserve CRLF bytes in native documents, but refuse raw characters that
/// Qt interprets as an extra line/block or an internal frame delimiter.
fn check_source_characters(source: &str) -> Result<(), String> {
    let mut line = 1;
    for (index, ch) in source.char_indices() {
        if ch == '\n' {
            line += 1;
        } else if matches!(ch, '\u{2028}' | '\u{2029}' | '\u{fdd0}' | '\u{fdd1}')
            || (ch < '\u{20}' && !matches!(ch, '\t' | '\r'))
            || (ch == '\r' && source.as_bytes().get(index + 1) != Some(&b'\n'))
        {
            return Err(msg::line(
                line,
                msg::source_character(format!("U+{:04X}", ch as u32)),
            ));
        }
    }
    Ok(())
}

fn read(source: &str) -> Result<(Vec<Line>, Vec<usize>), String> {
    check_source_budget(source.len())?;
    check_source_characters(source)?;
    let mut lines = Vec::new();
    let mut names = HashMap::new();
    let mut offset = 0;
    let mut references = 0;
    let mut coordinate_systems = 0;
    let mut numeric_nodes = 0;
    for (index, raw) in source.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += raw.len();
        let code = &raw[..delimiter_at(raw, '#').unwrap_or(raw.len())];
        if code.trim().is_empty() {
            continue;
        }
        let number = index + 1;
        if lines.len() == MAX_DECLARATIONS {
            return Err(msg::line(number, msg::declaration_limit(MAX_DECLARATIONS)));
        }
        let line = read_line(source, start..start + code.len(), number)
            .map_err(|message| msg::line(number, message))?;
        references += line.declaration.kind.references().len();
        if references > MAX_REFERENCES {
            return Err(msg::line(number, msg::reference_budget(MAX_REFERENCES)));
        }
        match &line.declaration.kind {
            Kind::Coordinates { .. } => {
                coordinate_systems += 1;
                if coordinate_systems > MAX_COORDINATE_SYSTEMS {
                    return Err(msg::line(
                        number,
                        msg::coordinate_system_budget(MAX_COORDINATE_SYSTEMS),
                    ));
                }
            }
            Kind::Scalar { expression, .. } | Kind::Function { expression, .. } => {
                numeric_nodes += expression.node_count();
                if numeric_nodes > MAX_NUMERIC_NODES {
                    return Err(msg::line(
                        number,
                        msg::numeric_node_budget(MAX_NUMERIC_NODES),
                    ));
                }
            }
            _ => {}
        }
        let name = &source[line.name.clone()];
        if names.insert(name, lines.len()).is_some() {
            return Err(msg::line(number, msg::duplicate_name(name)));
        }
        lines.push(line);
    }
    // Resolve after collecting all names so constructions can precede their points.
    let order = resolve(&lines, &names)?;
    Ok((lines, order))
}

pub(crate) struct Program {
    pub decls: Vec<Declaration>,
    pub order: Vec<usize>,
    pub locations: Vec<Location>,
}

/// Only free points have editable coordinate spans.
pub(crate) type Location = Option<[Range<usize>; 2]>;

pub fn compile(source: &str) -> Result<Program, String> {
    let (lines, order) = read(source)?;
    let (decls, locations) = lines
        .into_iter()
        .map(|line| {
            let location = matches!(line.declaration.kind, Kind::Point(..))
                .then(|| [line.arguments[0].clone(), line.arguments[1].clone()]);
            (line.declaration, location)
        })
        .unzip();
    Ok(Program {
        decls,
        order,
        locations,
    })
}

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

pub fn rename(source: &str, from: &str, to: &str) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let target_decl = &find(&lines, from)?.declaration;
    let target = target_decl.line;
    if matches!(target_decl.kind, Kind::Scalar { .. }) && matches!(to, "x" | "pi" | "e") {
        return Err(msg::line(target, msg::reserved_scalar_name()));
    }
    identifier(to).map_err(|message| msg::line(target, message))?;
    if from != to && lines.iter().any(|line| line.declaration.name == to) {
        return Err(msg::line(target, msg::duplicate_name(to)));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(source: &str) -> Result<Vec<Declaration>, String> {
        compile(source).map(|program| program.decls)
    }

    fn move_point(source: &str, name: &str, x: f64, y: f64) -> Result<String, String> {
        let mut source = source.to_owned();
        let mut program = compile(&source)?;
        let index = program.decls.iter().position(|d| d.name == name).unwrap();
        super::move_point(
            &mut source,
            &mut program.locations,
            index,
            &mut program.decls[index],
            (x, y),
        )?;
        Ok(source)
    }

    #[test]
    fn forward_references_and_collinear_points_keep_declaration_order() {
        let input = "t=triangle(A,B,C)\ni=incircle(A,B,C)\no=circumcircle(A,B,C)\nA=(0,0)\nB=(1,0)\nC=(2,0)";
        let rows = parse(input).unwrap();
        let points = ["A", "B", "C"].map(String::from);
        assert_eq!(rows[0].kind, Kind::Triangle(points.clone()));
        assert_eq!(rows[1].kind, Kind::Incircle(points.clone()));
        assert_eq!(rows[2].kind, Kind::Circumcircle(points));
        assert_eq!(rows[5].name, "C");
        assert!(parse("\n  # 空图稿\n").unwrap().is_empty());
    }

    #[test]
    fn invalid_declarations_report_the_source_line() {
        for line in [
            "1p=(0,0)",
            "A=(0,0)",
            "X=(NaN,1)",
            "X=(0,1e999)",
            "X=(-10001,1)",
            "X=(1,2,3)",
            "X=(1,2) extra",
            "X=triangle(A,B,Q)",
            "X=triangle(A,B,X)",
            "X=incircle(A,B)",
            "X=midpoint(A,B,A)",
            "X=circle(A)",
            "X=segment(A,)",
            "X=other(A,A,B)",
        ] {
            let error = parse(&format!("A=(1,1)\n# 注释\nB=(0,0)\n{line}")).unwrap_err();
            assert!(error.contains("Line 4:"), "{error}");
        }
    }

    #[test]
    fn constructions_can_share_chained_midpoints_in_any_order() {
        let source = "s=segment(N,B)\nc=circle(M,N)\nt=triangle(A,M,N)\nN=midpoint(M,B)\nM = midpoint( A, B ) # M\nA=(1,1)\nB=(3,3)";
        let rows = parse(source).unwrap();
        assert_eq!(rows[0].kind, Kind::Segment(["N", "B"].map(String::from)));
        assert_eq!(rows[1].kind, Kind::Circle(["M", "N"].map(String::from)));
        assert_eq!(rows[2].kind.references(), ["A", "M", "N"]);
        assert_eq!(rows[3].kind, Kind::Midpoint(["M", "B"].map(String::from)));
        assert!(move_point(source, "M", 5.0, 1.0).is_err());
        assert_eq!(rename(source,"M","K").unwrap(),
            "s=segment(N,B)\nc=circle(K,N)\nt=triangle(A,K,N)\nN=midpoint(K,B)\nK = midpoint( A, B ) # M\nA=(1,1)\nB=(3,3)");
    }

    #[test]
    fn cycle_diagnostic_shows_only_the_cycle_and_the_closing_reference() {
        let input = "s=segment(A,M)\nA=(0,0)\nM=midpoint(A,N)\n# comment\nN=midpoint(M,A)";
        let error = parse(input).unwrap_err();
        assert!(
            error.contains("Line 5:") && error.contains("M -> N -> M"),
            "{error}"
        );
        assert!(parse("A=midpoint(A,A)").unwrap_err().contains("A -> A"));
        assert!(parse("A=(0,0)\ns=segment(A,A)\nM=midpoint(A,s)")
            .unwrap_err()
            .contains("Line 3:"));
    }

    #[test]
    fn longest_point_chain_is_valid() {
        let mut input: String = (1..MAX_DECLARATIONS)
            .map(|i| format!("M{i}=midpoint(M{},M0)\n", i - 1))
            .rev()
            .collect();
        input.push_str("M0=(0,0)");
        let program = compile(&input).unwrap();
        assert_eq!(program.decls.len(), MAX_DECLARATIONS);
        assert_eq!(
            program.order,
            (0..MAX_DECLARATIONS).rev().collect::<Vec<_>>()
        );
    }

    #[test]
    fn names_are_limited_on_declaration_and_rename() {
        let name = "a".repeat(64);
        let source = format!("{name}=(1,1)");
        assert!(parse(&source).is_ok());
        assert!(parse(&format!("b{source}")).is_err());
        assert!(rename(&source, &name, &format!("{name}_")).is_err());
    }

    #[test]
    fn declaration_limit_counts_only_objects() {
        let source: String = (0..MAX_DECLARATIONS)
            .map(|i| format!("\nP{i}=(0,0)\n"))
            .collect();
        assert_eq!(parse(&source).unwrap().len(), MAX_DECLARATIONS);
        assert!(parse(&(source + &format!("P{MAX_DECLARATIONS}=(0,0)")))
            .unwrap_err()
            .contains(&MAX_DECLARATIONS.to_string()));
    }

    #[test]
    fn capacity_budgets_are_independent_of_declaration_count() {
        let comment = format!("#{}", "x".repeat(MAX_SOURCE_BYTES));
        assert!(parse(&comment)
            .unwrap_err()
            .contains(&MAX_SOURCE_BYTES.to_string()));
        let rows = vec![r#"s,"x""#; MAX_LEGEND_ROWS].join(",");
        let valid = format!("A=(0,0)\nB=(1,1)\ns=segment(A,B)\nL=legend(A,{rows})");
        assert!(parse(&valid).is_ok());
        let too_many = format!("{},s,\"x\")", valid.trim_end_matches(')'));
        assert!(parse(&too_many)
            .unwrap_err()
            .contains(&MAX_LEGEND_ROWS.to_string()));
        let mut many = "A=(0,0)\nB=(1,1)\ns=segment(A,B)\n".to_owned();
        for i in 0..=(MAX_REFERENCES / MAX_LEGEND_ROWS) {
            many.push_str(&format!("L{i}=legend(A,{rows})\n"));
        }
        assert!(parse(&many)
            .unwrap_err()
            .contains(&MAX_REFERENCES.to_string()));
    }

    #[test]
    fn moving_changes_only_the_affected_numeric_tokens() {
        let input = "# 点\r\n  _x1 = ( -1e4 , +2.0 ) # 位置\r\n";
        assert_eq!(
            move_point(input, "_x1", 10000.0, 2.0).unwrap(),
            "# 点\r\n  _x1 = ( 10000 , +2.0 ) # 位置\r\n"
        );
        assert!(move_point(input, "_x1", f64::INFINITY, 2.0).is_err());
    }

    #[test]
    fn renaming_only_targets_the_declaration_and_references() {
        let input = "triangle = (0,0) # triangle\ntriangle2=(1,1)\nt = triangle(triangle, triangle2,triangle)";
        let expected = "P = (0,0) # triangle\ntriangle2=(1,1)\nt = triangle(P, triangle2,P)";
        assert_eq!(rename(input, "triangle", "P").unwrap(), expected);
        assert!(rename(input, "triangle", "t").is_err());
        assert!(rename(input, "t", "x y").is_err());
        assert!(move_point(input, "t", 0.0, 1.0).is_err());
    }

    #[test]
    fn quoted_formulas_keep_delimiters_and_escape_sequences_during_rename() {
        let input = r#"f = formula(A, "\\vec{A}(x,y) + \"A#\"")  # A
A = (1, 2)"#;
        let renamed = rename(input, "A", "Origin").unwrap();
        assert_eq!(
            renamed,
            r#"f = formula(Origin, "\\vec{A}(x,y) + \"A#\"")  # A
Origin = (1, 2)"#
        );
        assert_eq!(
            parse(&renamed).unwrap()[0].kind,
            Kind::Formula {
                anchor: "Origin".into(),
                latex: r#"\vec{A}(x,y) + "A#""#.into()
            }
        );
    }

    #[test]
    fn invalid_formula_inputs_are_diagnosed_at_the_declaration() {
        assert_eq!(formula_text(r#""\\{x\\}""#).unwrap(), r"\{x\}");
        for formula in [
            r#"formula(A, "\\frac{")"#,
            r#"formula(A, "a}")"#,
            &format!("formula(A, \"{}x{}\")", "{".repeat(33), "}".repeat(33)),
            r#"formula(A, "")"#,
            r#"formula(A, "  ")"#,
            r#"formula(A, "\frac{1}{2}")"#,
            r#"formula(A, "\vec{A}")"#,
            r#"formula(A, F)"#,
            r#"formula(A, "F", "G")"#,
            r#"formula(A, "F)"#,
            r#"formula(c, "F")"#,
            r#"formula(other, "F")"#,
            &format!("formula(A, \"{}\")", "a".repeat(1025)),
        ] {
            let source = format!("A=(0,0)\nc=circle(A,A)\nf={formula}");
            let error = parse(&source).unwrap_err();
            assert!(error.contains("Line 3:"), "{error}");
        }
    }
}
