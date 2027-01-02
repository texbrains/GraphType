use super::{Edit, Scene};
use crate::{messages as msg, syntax, Point, Shape, MAX_PATH_SEGMENTS};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};

/// A direct gesture is editable input, not a display primitive.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DrawingMode {
    Point,
    Segment,
    Line,
    Arrow,
    Circle,
    Polyline,
    Polygon,
    Bezier,
    Path,
    ClosedPath,
    Triangle,
    Midpoint,
    PerpendicularBisector,
    Foot,
    Parallel,
    Perpendicular,
    Intersect,
    Tangent,
    Bisector,
    LineBisector,
    Angle,
    RightAngle,
    Ticks,
    ParallelMark,
    Incircle,
    Circumcircle,
    Measure,
    Distance,
    Formula,
    Text,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingNode {
    #[serde(default)]
    pub id: Option<u32>,
    /// Zero-based side of an existing triangle, referring to its real vertex identities.
    #[serde(default)]
    pub side: Option<usize>,
    #[serde(default)]
    pub position: Option<Point>,
    #[serde(default, rename = "draftIndex")]
    pub draft_index: Option<usize>,
}

impl Scene {
    pub(super) fn draw(
        &mut self,
        mode: DrawingMode,
        points: Vec<DrawingNode>,
        arities: Vec<usize>,
        branch: Option<u8>,
        content: Option<String>,
        last_id: &mut u32,
    ) -> Result<(), String> {
        use DrawingMode::*;
        let invalid = || msg::drawing_input().to_string();
        if points.is_empty() || points.len() > 1 + 3 * MAX_PATH_SEGMENTS {
            return Err(invalid());
        }
        let count = points.len();
        let geometric = matches!(
            mode,
            Triangle
                | Midpoint
                | PerpendicularBisector
                | Foot
                | Parallel
                | Perpendicular
                | Intersect
                | Tangent
                | Bisector
                | LineBisector
                | Angle
                | RightAngle
                | Ticks
                | ParallelMark
                | Incircle
                | Circumcircle
                | Measure
                | Distance
                | Formula
                | Text
        );
        let branching = matches!(
            mode,
            Intersect | Tangent | LineBisector | Ticks | ParallelMark
        );
        let annotation = matches!(mode, Formula | Text);
        if branch.is_some_and(|b| {
            !branching
                || !(1..=if matches!(mode, Ticks | ParallelMark) {
                    3
                } else {
                    2
                })
                    .contains(&b)
        }) || annotation != content.is_some()
            || content.as_ref().is_some_and(|s| s.trim().is_empty())
            || geometric && count > 3
        {
            return Err(invalid());
        }
        let branch = branch.unwrap_or(1);
        let mut verbs = match mode {
            Point if count == 1 => vec![],
            Segment | Line | Arrow | Circle if count == 2 => vec![1],
            Polyline if count >= 2 => vec![1; count - 1],
            Polygon if count >= 3 => vec![1; count - 1],
            Bezier if matches!(count, 3 | 4) => vec![count - 1],
            Path | ClosedPath if !arities.is_empty() => arities.clone(),
            _ if geometric => vec![],
            _ => return Err(invalid()),
        };
        if (!matches!(mode, Path | ClosedPath) && !arities.is_empty())
            || verbs.len() > MAX_PATH_SEGMENTS
            || !verbs.iter().all(|n| (1..=3).contains(n))
            || (!geometric && 1 + verbs.iter().sum::<usize>() != count)
            || (mode == ClosedPath && count < 3)
        {
            return Err(invalid());
        }
        let mut used: BTreeSet<_> = self.doc.objects.keys().cloned().collect();
        let ids: HashMap<_, _> = self
            .doc
            .objects
            .iter()
            .map(|(n, i)| (i.id, n.clone()))
            .collect();
        let mut fresh = |prefix: &str| {
            for i in 0.. {
                let name = if prefix.is_empty() && i < 26 {
                    char::from(b'A' + i as u8).to_string()
                } else {
                    let base = if prefix.is_empty() { "P" } else { prefix };
                    if i == 0 {
                        base.to_string()
                    } else {
                        format!("{base}{i}")
                    }
                };
                if used.insert(name.clone()) {
                    return name;
                }
            }
            unreachable!()
        };
        let mut lines = vec![];
        let mut refs = vec![];
        let mut coordinates = vec![];
        let mut shapes = vec![];
        let mut edge_inputs = vec![];
        let mut helpers = vec![];
        let mut hidden_construction = vec![];
        for node in points {
            match (node.id, node.position, node.draft_index, node.side) {
                (Some(id), None, None, Some(side)) if geometric && side < 3 => {
                    let name = ids.get(&id).ok_or_else(invalid)?;
                    let crate::Kind::Triangle(vertices) = &self.decls[self.index(name)?].kind
                    else {
                        return Err(invalid());
                    };
                    let ends = [vertices[side].clone(), vertices[(side + 1) % 3].clone()];
                    let [Some(Shape::Point(a)), Some(Shape::Point(b))] =
                        [self.shape(&ends[0]), self.shape(&ends[1])]
                    else {
                        return Err(invalid());
                    };
                    if a == b {
                        return Err(msg::drawing_degenerate().into());
                    }
                    let reference = if matches!(
                        mode,
                        Foot | Parallel
                            | Perpendicular
                            | Intersect
                            | LineBisector
                            | Ticks
                            | ParallelMark
                            | Measure
                            | PerpendicularBisector
                            | Formula
                            | Text
                    ) {
                        let edge = fresh("s");
                        lines.push(format!("{edge} = segment({}, {})", ends[0], ends[1]));
                        hidden_construction.push(edge.clone());
                        edge
                    } else if matches!(mode, Midpoint | Angle | RightAngle | Bisector) {
                        name.clone()
                    } else {
                        return Err(invalid());
                    };
                    refs.push(reference);
                    coordinates.push((0., 0.));
                    shapes.push(Shape::Segment([a, b]));
                    edge_inputs.push(Some(ends));
                }
                (Some(id), None, None, None) if mode != Point => {
                    let name = ids.get(&id).ok_or_else(invalid)?;
                    let shape = self.shape(name).ok_or_else(invalid)?;
                    let p = match shape {
                        Shape::Point(p) => p,
                        _ if geometric => (0., 0.),
                        _ => return Err(invalid()),
                    };
                    refs.push(name.clone());
                    coordinates.push(p);
                    shapes.push(shape);
                    edge_inputs.push(match &self.decls[self.index(name)?].kind {
                        crate::Kind::Segment(p) | crate::Kind::Arrow(p) => Some(p.clone()),
                        _ => None,
                    });
                }
                (None, Some((x, y)), None, None) => {
                    syntax::coordinate(x)?;
                    syntax::coordinate(y)?;
                    let name = fresh(if mode == Point { "" } else { "N" });
                    lines.push(format!("{name} = ({x}, {y})"));
                    if mode != Point {
                        helpers.push(name.clone());
                    }
                    refs.push(name);
                    coordinates.push((x, y));
                    shapes.push(Shape::Point((x, y)));
                    edge_inputs.push(None);
                }
                (None, None, Some(i), None)
                    if i < refs.len() && mode != Point && matches!(shapes[i], Shape::Point(_)) =>
                {
                    refs.push(refs[i].clone());
                    coordinates.push(coordinates[i]);
                    shapes.push(shapes[i]);
                    edge_inputs.push(None);
                }
                _ => return Err(invalid()),
            }
        }
        let mut start = 0;
        for arity in &verbs {
            let end = start + arity;
            // Coincident Bezier control points can be meaningful. Reject
            // only a collapsed segment, not a well-defined closed loop.
            if coordinates[start + 1..=end]
                .iter()
                .all(|p| *p == coordinates[start])
            {
                return Err(msg::drawing_degenerate().into());
            }
            start = end;
        }
        if matches!(mode, Polygon | ClosedPath)
            && coordinates.first() == coordinates.last()
            && verbs.last() == Some(&1)
        {
            // Close is an implicit segment: don't add a second zero-length edge.
            return Err(msg::drawing_degenerate().into());
        }
        let root = if geometric {
            let is_point = |i: usize| matches!(shapes.get(i), Some(Shape::Point(_)));
            let axis = |i: usize| {
                matches!(
                    shapes.get(i),
                    Some(Shape::Line(_) | Shape::Segment(_) | Shape::Arrow(_))
                )
            };
            let circle = |i: usize| matches!(shapes.get(i), Some(Shape::Circle(_)));
            let edge_refs = |i: usize| edge_inputs.get(i).cloned().flatten();
            let triangle_refs = |i: usize| -> Option<[String; 3]> {
                let d = &self.decls[self.index(&refs[i]).ok()?];
                match &d.kind {
                    crate::Kind::Triangle(p) => Some(p.clone()),
                    _ => None,
                }
            };
            let two_points = || -> Option<[String; 2]> {
                if count == 2 && is_point(0) && is_point(1) {
                    Some([refs[0].clone(), refs[1].clone()])
                } else if count == 1 {
                    edge_refs(0)
                } else {
                    None
                }
            };
            let corners = || -> Option<[String; 3]> {
                if count == 3 && (0..3).all(is_point) {
                    return Some([refs[0].clone(), refs[1].clone(), refs[2].clone()]);
                }
                if count != 2 {
                    return None;
                }
                let (a, b) = (edge_refs(0)?, edge_refs(1)?);
                // Real identity, not coincident pixels, establishes a common vertex.
                let common: Vec<_> = a.iter().filter(|p| b.contains(p)).collect();
                if common.len() != 1 {
                    return None;
                }
                let v = common[0];
                Some([
                    a.iter().find(|p| *p != v)?.clone(),
                    v.clone(),
                    b.iter().find(|p| *p != v)?.clone(),
                ])
            };
            let mut call = |prefix: &str, function: &str, args: Vec<String>| {
                let name = fresh(prefix);
                lines.push(format!("{name} = {function}({})", args.join(", ")));
                name
            };
            match mode {
                Triangle if count == 3 && (0..3).all(is_point) => {
                    call("tri", "triangle", refs.clone())
                }
                Midpoint => call("M", "midpoint", two_points().ok_or_else(invalid)?.to_vec()),
                PerpendicularBisector => {
                    let ends = two_points().ok_or_else(invalid)?;
                    let mid = call("M", "midpoint", ends.to_vec());
                    hidden_construction.push(mid.clone());
                    let line = if count == 1 {
                        refs[0].clone()
                    } else {
                        let line = call("l", "line", ends.to_vec());
                        hidden_construction.push(line.clone());
                        line
                    };
                    call("b", "perpendicular", vec![mid, line])
                }
                Foot | Parallel | Perpendicular | Tangent if count == 2 => {
                    let p = if is_point(0) {
                        0
                    } else if is_point(1) {
                        1
                    } else {
                        return Err(invalid());
                    };
                    let other = 1 - p;
                    if !(if mode == Tangent {
                        circle(other)
                    } else {
                        axis(other)
                    }) {
                        return Err(invalid());
                    }
                    let mut args = vec![refs[p].clone(), refs[other].clone()];
                    if mode == Tangent && branch != 1 {
                        args.push(branch.to_string());
                    }
                    let (prefix, f) = match mode {
                        Foot => ("H", "foot"),
                        Parallel => ("p", "parallel"),
                        Perpendicular => ("n", "perpendicular"),
                        _ => ("t", "tangent"),
                    };
                    call(prefix, f, args)
                }
                Intersect | LineBisector
                    if count == 2
                        && (0..2).all(|i| axis(i) || (mode == Intersect && circle(i))) =>
                {
                    let mut args = refs.clone();
                    if branch != 1 {
                        args.push(branch.to_string());
                    }
                    let (p, f) = if mode == Intersect {
                        ("I", "intersect")
                    } else {
                        ("b", "linebisector")
                    };
                    call(p, f, args)
                }
                Angle | RightAngle | Bisector => {
                    let (p, f) = match mode {
                        Angle => ("a", "angle"),
                        RightAngle => ("r", "rightangle"),
                        _ => ("b", "bisector"),
                    };
                    call(p, f, corners().ok_or_else(invalid)?.to_vec())
                }
                Ticks | ParallelMark if count == 1 && edge_refs(0).is_some() => {
                    let mut args = refs.clone();
                    if branch != 1 {
                        args.push(branch.to_string());
                    }
                    let (p, f) = if mode == Ticks {
                        ("k", "ticks")
                    } else {
                        ("m", "parallelmark")
                    };
                    call(p, f, args)
                }
                Incircle | Circumcircle => {
                    let args = if count == 3 && (0..3).all(is_point) {
                        refs.clone()
                    } else if count == 1 {
                        triangle_refs(0).ok_or_else(invalid)?.to_vec()
                    } else {
                        return Err(invalid());
                    };
                    let (p, f) = if mode == Incircle {
                        ("ci", "incircle")
                    } else {
                        ("co", "circumcircle")
                    };
                    call(p, f, args)
                }
                Measure
                    if count == 1
                        && matches!(
                            shapes[0],
                            Shape::Point(_)
                                | Shape::Segment(_)
                                | Shape::Arrow(_)
                                | Shape::Circle(_)
                                | Shape::Triangle(_)
                                | Shape::Angle(..)
                        ) =>
                {
                    call("m", "measure", refs.clone())
                }
                Distance if count == 2 && is_point(0) && is_point(1) => {
                    let edge = call("s", "segment", refs.clone());
                    hidden_construction.push(edge.clone());
                    call("m", "measure", vec![edge])
                }
                Formula | Text
                    if count == 1
                        && matches!(
                            shapes[0],
                            Shape::Point(_) | Shape::Segment(_) | Shape::Arrow(_)
                        ) =>
                {
                    let argument = serde_json::to_string(&content.ok_or_else(invalid)?)
                        .map_err(|_| invalid())?;
                    call(
                        "note",
                        if mode == Formula { "formula" } else { "text" },
                        vec![refs[0].clone(), argument],
                    )
                }
                _ => return Err(invalid()),
            }
        } else if mode == Point {
            refs[0].clone()
        } else {
            let (prefix, function) = match mode {
                Segment => ("s", "segment"),
                Line => ("l", "line"),
                Arrow => ("v", "arrow"),
                Circle => ("c", "circle"),
                Polyline => ("path", "polyline"),
                Polygon => ("path", "polygon"),
                Bezier => ("path", "bezier"),
                Path | ClosedPath => ("path", "path"),
                _ => unreachable!(),
            };
            let name = fresh(prefix);
            let arguments = if matches!(mode, Path | ClosedPath) {
                let mut args = vec![refs[0].clone()];
                let mut i = 1;
                for arity in verbs.drain(..) {
                    let verb = ["", "line", "quad", "cubic"][arity];
                    args.push(format!("{verb}({})", refs[i..i + arity].join(", ")));
                    i += arity;
                }
                if mode == ClosedPath {
                    args.push("close".into());
                }
                args.join(", ")
            } else {
                refs.join(", ")
            };
            lines.push(format!("{name} = {function}({arguments})"));
            name
        };
        // Editor::edit owns the isolated draft and ID counter. All statements
        // compile/evaluate once; no partial point or history survives rejection.
        self.update(
            Edit::Append {
                source: lines.join("\n"),
            },
            last_id,
        )?;
        if self.shape(&root).is_none()
            || (mode == Triangle && self.geometry.warning_text(self.index(&root)?).is_some())
        {
            return Err(self
                .geometry
                .warning_text(self.index(&root)?)
                .map(str::to_owned)
                .unwrap_or_else(|| msg::drawing_degenerate().into()));
        }
        for helper in hidden_construction {
            self.item_mut(&helper)?.hidden = true;
        }
        for helper in helpers {
            let item = self.item_mut(&helper)?;
            item.hidden = true;
            item.auto_helper = true;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SelectionMode {
    PointOn,
    TangentAt,
    Trim,
    Union,
    Intersection,
    Difference,
    Xor,
    Center,
}

impl Scene {
    pub(super) fn construct_selection(
        &mut self,
        mode: SelectionMode,
        ids: Vec<u32>,
        parameters: Vec<f64>,
        last_id: &mut u32,
    ) -> Result<(), String> {
        use SelectionMode::*;
        let invalid = || msg::drawing_input().to_string();
        let region = matches!(mode, Union | Intersection | Difference | Xor);
        if ids.len() != if region { 2 } else { 1 }
            || (region && ids[0] == ids[1])
            || parameters.len()
                != match mode {
                    PointOn | TangentAt => 1,
                    Trim => 2,
                    _ => 0,
                }
            || parameters.iter().any(|x| !x.is_finite())
        {
            return Err(invalid());
        }
        let names: Vec<_> = ids
            .iter()
            .map(|id| {
                self.doc
                    .objects
                    .iter()
                    .find(|(_, i)| i.id == *id)
                    .map(|(n, _)| n.clone())
                    .ok_or_else(invalid)
            })
            .collect::<Result<_, _>>()?;
        let mut used: BTreeSet<_> = self.doc.objects.keys().cloned().collect();
        let mut fresh = |prefix: &str| {
            (0..)
                .map(|i| {
                    if i == 0 {
                        prefix.to_owned()
                    } else {
                        format!("{prefix}{i}")
                    }
                })
                .find(|n| used.insert(n.clone()))
                .unwrap()
        };
        let mut lines = vec![];
        let first = &names[0];
        let mut args = names.clone();
        let (prefix, function) = match mode {
            PointOn | TangentAt | Trim => {
                let curve = self.curve_geometry(first).ok_or_else(invalid)?;
                if parameters
                    .iter()
                    .any(|&t| t < curve.domain[0] || t > curve.domain[1])
                    || (mode == Trim && parameters[0] >= parameters[1])
                {
                    return Err(invalid());
                }
                args.extend(parameters.iter().map(ToString::to_string));
                match mode {
                    PointOn => ("P", "pointon"),
                    TangentAt => ("t", "tangentat"),
                    _ => ("cut", "trim"),
                }
            }
            Center => {
                if !matches!(self.shape(first), Some(Shape::Circle(_))) {
                    return Err(invalid());
                }
                ("O", "center")
            }
            Union | Intersection | Difference | Xor => {
                if names.iter().any(|n| {
                    !matches!(
                        self.shape(n),
                        Some(Shape::Circle(_) | Shape::Triangle(_) | Shape::Region | Shape::Path)
                    ) || matches!(self.shape(n), Some(Shape::Path))
                        && self.decls[self.index(n).unwrap()].kind.appearance().0 != "closedpath"
                }) {
                    return Err(invalid());
                }
                (
                    "R",
                    match mode {
                        Union => "union",
                        Intersection => "intersection",
                        Difference => "difference",
                        _ => "xor",
                    },
                )
            }
        };
        let root = fresh(prefix);
        lines.push(format!("{root} = {function}({})", args.join(", ")));
        self.update(
            Edit::Append {
                source: lines.join("\n"),
            },
            last_id,
        )?;
        if self.shape(&root).is_none() {
            return Err(self
                .geometry
                .warning_text(self.index(&root)?)
                .map(str::to_owned)
                .unwrap_or_else(|| msg::drawing_degenerate().into()));
        }
        Ok(())
    }
}
