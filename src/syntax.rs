//! Line-based geometry declarations. Edits target token spans in the original UTF-8 text.

use crate::{messages as msg, Point};
use std::collections::HashMap;
use std::ops::Range;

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
    Segment([String; 2]),
    Arrow([String; 2]),
    Formula { anchor: String, latex: String },
    Midpoint([String; 2]),
    Circle([String; 2]),
    Triangle([String; 3]),
    Incircle([String; 3]),
    Circumcircle([String; 3]),
}

impl Kind {
    pub fn references(&self) -> &[String] {
        match self {
            Self::Point(..) => &[],
            Self::Segment(p) | Self::Arrow(p) | Self::Midpoint(p) | Self::Circle(p) => p,
            Self::Formula { anchor, .. } => std::slice::from_ref(anchor),
            Self::Triangle(p) | Self::Incircle(p) | Self::Circumcircle(p) => p,
        }
    }

    pub fn is_point(&self) -> bool {
        matches!(self, Self::Point(..) | Self::Midpoint(_))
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

// A formula's quoted JSON string can contain commas, parentheses and '#'.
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

// The typesetter also accepts partial editor input. A committed annotation
// needs complete groups, and nesting must be bounded before recursive layout.
fn formula_text(token: &str) -> Result<String, String> {
    let latex: String = serde_json::from_str(token).map_err(|_| msg::formula_string())?;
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
    Ok(latex)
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
    let mut arguments = vec![take(',')?];
    if matches!(function, "triangle" | "incircle" | "circumcircle") {
        arguments.push(take(',')?);
    }
    arguments.push(take(')')?);
    if !source[start..code.end].trim().is_empty() {
        return Err(msg::trailing_text().into());
    }
    let arg = |i: usize| &source[arguments[i].clone()];
    let kind = if function.is_empty() {
        let value =
            |text: &str| coordinate(text.parse().map_err(|_| msg::invalid_coordinate(text))?);
        Kind::Point(value(arg(0))?, value(arg(1))?)
    } else if function == "formula" {
        identifier(arg(0))?;
        Kind::Formula {
            anchor: arg(0).into(),
            latex: formula_text(arg(1))?,
        }
    } else {
        let point = |index| {
            let name = arg(index);
            identifier(name)?;
            Ok::<_, String>(name.to_owned())
        };
        let a = point(0)?;
        let b = point(1)?;
        match function {
            "segment" => Kind::Segment([a, b]),
            "arrow" => Kind::Arrow([a, b]),
            "midpoint" => Kind::Midpoint([a, b]),
            "circle" => Kind::Circle([a, b]),
            "triangle" => Kind::Triangle([a, b, point(2)?]),
            "incircle" => Kind::Incircle([a, b, point(2)?]),
            "circumcircle" => Kind::Circumcircle([a, b, point(2)?]),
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

fn resolve(
    index: usize,
    lines: &[Line],
    names: &HashMap<&str, usize>,
    done: &mut [bool],
    path: &mut Vec<usize>,
    order: &mut Vec<usize>,
) -> Result<(), String> {
    if done[index] {
        return Ok(());
    }
    let decl = &lines[index].declaration;
    path.push(index);
    for name in decl.kind.references() {
        let Some(&next) = names.get(name.as_str()) else {
            return Err(msg::line(decl.line, msg::undefined(name)));
        };
        if let Some(first) = path.iter().position(|&i| i == next) {
            path.push(next);
            let cycle = path[first..]
                .iter()
                .map(|&i| lines[i].declaration.name.as_str())
                .collect::<Vec<_>>()
                .join(" -> ");
            return Err(msg::line(decl.line, msg::cycle(cycle)));
        }
        let target = &lines[next].declaration.kind;
        if matches!(decl.kind, Kind::Formula { .. }) {
            if !target.is_point() && !matches!(target, Kind::Segment(_) | Kind::Arrow(_)) {
                return Err(msg::line(decl.line, msg::invalid_anchor(name)));
            }
        } else if !target.is_point() {
            return Err(msg::line(decl.line, msg::not_point(name)));
        }
        resolve(next, lines, names, done, path, order)?;
    }
    path.pop();
    done[index] = true;
    order.push(index);
    Ok(())
}

fn read(source: &str) -> Result<(Vec<Line>, Vec<usize>), String> {
    let mut lines = Vec::new();
    let mut names = HashMap::new();
    let mut offset = 0;
    for (index, raw) in source.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += raw.len();
        let code = &raw[..delimiter_at(raw, '#').unwrap_or(raw.len())];
        if code.trim().is_empty() {
            continue;
        }
        let number = index + 1;
        if lines.len() == 512 {
            return Err(msg::line(number, msg::declaration_limit()));
        }
        let line = read_line(source, start..start + code.len(), number)
            .map_err(|message| msg::line(number, message))?;
        let name = &source[line.name.clone()];
        if names.insert(name, lines.len()).is_some() {
            return Err(msg::line(number, msg::duplicate_name(name)));
        }
        lines.push(line);
    }
    // Resolve after collecting all names so constructions can precede their points.
    let mut done = vec![false; lines.len()];
    let mut path = Vec::new();
    let mut order = Vec::with_capacity(lines.len());
    for index in 0..lines.len() {
        resolve(index, &lines, &names, &mut done, &mut path, &mut order)?;
    }
    Ok((lines, order))
}

pub(crate) struct Program {
    pub decls: Vec<Declaration>,
    pub order: Vec<usize>,
    pub locations: Vec<Location>,
}

#[derive(Clone)]
pub(crate) struct Location {
    first: Range<usize>,
    second: Range<usize>,
}

/// Every construct takes at least two arguments. For a free point these are
/// the exact UTF-8 byte ranges to patch during a drag.
pub fn compile(source: &str) -> Result<Program, String> {
    let (lines, order) = read(source)?;
    let (decls, locations) = lines
        .into_iter()
        .map(|line| {
            let location = Location {
                first: line.arguments[0].clone(),
                second: line.arguments[1].clone(),
            };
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

fn replace_coordinate(source: &mut String, span: &mut Range<usize>, old: f64, new: f64) -> isize {
    if old == new {
        return 0;
    }
    let text = new.to_string();
    let delta = text.len() as isize - span.len() as isize;
    source.replace_range(span.clone(), &text);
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
    let line = &mut locations[index];
    let Kind::Point(old_x, old_y) = decl.kind else {
        return Err(msg::line(decl.line, msg::not_free(&decl.name)));
    };
    if (old_x, old_y) == (x, y) {
        return Ok(false);
    }
    for value in [x, y] {
        coordinate(value).map_err(|message| msg::line(decl.line, message))?;
    }

    // Patch right to left so both ranges refer to the original source.
    let dy = replace_coordinate(source, &mut line.second, old_y, y);
    let dx = replace_coordinate(source, &mut line.first, old_x, x);
    shift(&mut line.second, dx);
    let delta = dx + dy;
    if delta != 0 {
        for next in &mut locations[index + 1..] {
            shift(&mut next.first, delta);
            shift(&mut next.second, delta);
        }
    }
    decl.kind = Kind::Point(x, y);
    Ok(true)
}

pub fn rename(source: &str, from: &str, to: &str) -> Result<String, String> {
    let (lines, _) = read(source)?;
    let target = find(&lines, from)?.declaration.line;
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
        let mut input: String = (1..512)
            .map(|i| format!("M{i}=midpoint(M{},M0)\n", i - 1))
            .rev()
            .collect();
        input.push_str("M0=(0,0)");
        assert_eq!(parse(&input).unwrap().len(), 512);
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
        let source: String = (0..512).map(|i| format!("\nP{i}=(0,0)\n")).collect();
        assert_eq!(parse(&source).unwrap().len(), 512);
        assert!(parse(&(source + "P512=(0,0)")).is_err());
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
