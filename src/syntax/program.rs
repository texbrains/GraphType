//! Source validation, resource budgets and dependency-ordered compilation.
use super::parser::{delimiter_at, read_line, Line};
use super::{
    Declaration, Kind, MAX_COORDINATE_SYSTEMS, MAX_DECLARATIONS, MAX_NUMERIC_NODES, MAX_REFERENCES,
    MAX_SOURCE_BYTES,
};
use crate::messages as msg;
use std::collections::HashMap;
use std::ops::Range;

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

pub(super) fn read(source: &str) -> Result<(Vec<Line>, Vec<usize>), String> {
    check_source_budget(source.len())?;
    check_source_characters(source)?;
    let mut lines = Vec::new();
    let mut names = HashMap::new();
    let mut offset = 0;
    let mut references = 0;
    let mut coordinate_systems = 0;
    let mut regions = 0;
    let mut curve_operations = 0;
    let mut loci = 0;
    let mut inequalities = 0;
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
        if matches!(line.declaration.kind, Kind::Coordinates { .. }) {
            coordinate_systems += 1;
            if coordinate_systems > MAX_COORDINATE_SYSTEMS {
                return Err(msg::line(
                    number,
                    msg::coordinate_system_budget(MAX_COORDINATE_SYSTEMS),
                ));
            }
        }
        if matches!(
            line.declaration.kind,
            Kind::CurveOperation {
                op: crate::CurveOp::Locus,
                ..
            }
        ) {
            loci += 1;
            if loci > 4 {
                return Err(msg::line(number, msg::locus_limit()));
            }
        }
        if matches!(line.declaration.kind, Kind::CurveOperation { .. }) {
            curve_operations += 1;
            if curve_operations > crate::MAX_CURVE_OPERATIONS {
                return Err(msg::line(
                    number,
                    msg::curve_operation_limit(crate::MAX_CURVE_OPERATIONS),
                ));
            }
        }
        if matches!(line.declaration.kind, Kind::Region { .. }) {
            regions += 1;
            if regions > crate::MAX_REGIONS {
                return Err(msg::line(number, msg::region_limit(crate::MAX_REGIONS)));
            }
        }
        if matches!(
            line.declaration.kind,
            Kind::Region {
                spec: crate::RegionSpec::Inequality { .. },
                ..
            }
        ) {
            inequalities += 1;
            if inequalities > 12 {
                return Err(msg::line(number, msg::inequality_limit(12)));
            }
        }
        numeric_nodes += line
            .declaration
            .kind
            .numeric_expressions()
            .into_iter()
            .flatten()
            .map(crate::numeric::Expr::node_count)
            .sum::<usize>();
        if numeric_nodes > MAX_NUMERIC_NODES {
            return Err(msg::line(
                number,
                msg::numeric_node_budget(MAX_NUMERIC_NODES),
            ));
        }
        let name = &source[line.name.clone()];
        if names.insert(name, lines.len()).is_some() {
            return Err(msg::line(number, msg::duplicate_name(name)));
        }
        lines.push(line);
    }
    // Resolve after collecting all names so constructions can precede their points.
    let order = resolve(&lines, &names)?;
    // Count all call occurrences, including lazy branches, before accepting
    // any source. This is also the upper bound used by the adaptive sampler.
    // Function bodies cannot call named functions, so costs need no recursive expansion.
    let mut expanded_nodes = 0;
    for line in &lines {
        for expression in line
            .declaration
            .kind
            .numeric_expressions()
            .into_iter()
            .flatten()
        {
            let cost = expression
                .expanded_cost(|name| {
                    let target = &lines[*names.get(name)?].declaration.kind;
                    match target {
                        Kind::NamedFunction { expression, .. } => Some(expression.node_count()),
                        _ => None,
                    }
                })
                .ok_or_else(|| {
                    msg::line(
                        line.declaration.line,
                        msg::expanded_expr_budget(crate::numeric::MAX_EVAL_STEPS),
                    )
                })?;
            expanded_nodes += cost;
            if expanded_nodes > MAX_NUMERIC_NODES {
                return Err(msg::line(
                    line.declaration.line,
                    msg::numeric_node_budget(MAX_NUMERIC_NODES),
                ));
            }
        }
    }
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
