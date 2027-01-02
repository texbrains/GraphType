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
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrawingNode {
    #[serde(default)]
    pub id: Option<u32>,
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
        last_id: &mut u32,
    ) -> Result<(), String> {
        use DrawingMode::*;
        let invalid = || msg::drawing_input().to_string();
        if points.is_empty() || points.len() > 1 + 3 * MAX_PATH_SEGMENTS {
            return Err(invalid());
        }
        let count = points.len();
        let mut verbs = match mode {
            Point if count == 1 => vec![],
            Segment | Line | Arrow | Circle if count == 2 => vec![1],
            Polyline if count >= 2 => vec![1; count - 1],
            Polygon if count >= 3 => vec![1; count - 1],
            Bezier if matches!(count, 3 | 4) => vec![count - 1],
            Path | ClosedPath if !arities.is_empty() => arities.clone(),
            _ => return Err(invalid()),
        };
        if (!matches!(mode, Path | ClosedPath) && !arities.is_empty())
            || verbs.len() > MAX_PATH_SEGMENTS
            || !verbs.iter().all(|n| (1..=3).contains(n))
            || 1 + verbs.iter().sum::<usize>() != count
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
        let mut helpers = vec![];
        for node in points {
            match (node.id, node.position, node.draft_index) {
                (Some(id), None, None) if mode != Point => {
                    let name = ids.get(&id).ok_or_else(invalid)?;
                    let Some(Shape::Point(p)) = self.shape(name) else {
                        return Err(invalid());
                    };
                    refs.push(name.clone());
                    coordinates.push(p);
                }
                (None, Some((x, y)), None) => {
                    syntax::coordinate(x)?;
                    syntax::coordinate(y)?;
                    let name = fresh(if mode == Point { "" } else { "N" });
                    lines.push(format!("{name} = ({x}, {y})"));
                    if mode != Point {
                        helpers.push(name.clone());
                    }
                    refs.push(name);
                    coordinates.push((x, y));
                }
                (None, None, Some(i)) if i < refs.len() && mode != Point => {
                    refs.push(refs[i].clone());
                    coordinates.push(coordinates[i]);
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
        let root = if mode == Point {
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
                Point => unreachable!(),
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
        if self.shape(&root).is_none() {
            return Err(msg::drawing_degenerate().into());
        }
        for helper in helpers {
            let item = self.item_mut(&helper)?;
            item.hidden = true;
            item.auto_helper = true;
        }
        Ok(())
    }
}
