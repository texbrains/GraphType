//! Alignment and distribution in the workspace projection. Geometry is moved
//! through independent roots; standalone annotation anchors remain unchanged.
use super::Scene;
use crate::{messages as msg, syntax, DisplayList, Kind, Point, Shape};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrangeMode {
    Left,
    Hcenter,
    Right,
    Top,
    Vcenter,
    Bottom,
    DistributeHorizontal,
    DistributeVertical,
    DistributeHorizontalGaps,
    DistributeVerticalGaps,
}

impl ArrangeMode {
    fn distribute(self) -> bool {
        matches!(
            self,
            Self::DistributeHorizontal
                | Self::DistributeVertical
                | Self::DistributeHorizontalGaps
                | Self::DistributeVerticalGaps
        )
    }

    fn gaps(self) -> bool {
        matches!(
            self,
            Self::DistributeHorizontalGaps | Self::DistributeVerticalGaps
        )
    }

    fn axis(self) -> usize {
        usize::from(matches!(
            self,
            Self::Top
                | Self::Vcenter
                | Self::Bottom
                | Self::DistributeVertical
                | Self::DistributeVerticalGaps
        ))
    }

    fn position(self, bounds: [f64; 4]) -> f64 {
        let axis = self.axis();
        match self {
            Self::Left | Self::Top => bounds[axis],
            Self::Right | Self::Bottom => bounds[axis + 2],
            _ => bounds[axis].midpoint(bounds[axis + 2]),
        }
    }
}

struct Target {
    name: String,
    id: u32,
    bounds: [f64; 4],
    point: Option<Point>,
    offset: Option<Point>,
    roots: Vec<String>,
}

fn union(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

impl Scene {
    pub(super) fn arrange(&mut self, names: Vec<String>, mode: ArrangeMode) -> Result<(), String> {
        let selected: HashSet<_> = names.iter().collect();
        let minimum = if mode.distribute() { 3 } else { 2 };
        if selected.len() < minimum {
            return Err(msg::arrange_minimum(minimum));
        }
        let mut list = Vec::new();
        let mut all_roots = HashSet::new();
        let mut label_group = None;
        let frame = self.frame();
        let display = DisplayList::build_workspace(self, None)?;
        // Canonical source order, not the order of input names.
        for name in &names {
            self.editable(name)?;
        }
        for decl in self.decls.iter().filter(|d| selected.contains(&d.name)) {
            let name = &decl.name;
            let item = &self.doc.objects[name];
            let shape = self
                .shape(name)
                .ok_or_else(|| msg::arrange_unavailable(name))?;
            let is_label = matches!(shape, Shape::Formula(_));
            if label_group.is_some_and(|labels| labels != is_label) {
                return Err(msg::arrange_mixed().into());
            }
            label_group = Some(is_label);
            if item.hidden || matches!(shape, Shape::Line(_)) {
                return Err(msg::arrange_unavailable(name));
            }
            let graphics: Vec<_> = display
                .nodes
                .values()
                .filter(|node| {
                    node.id == item.id && node.visible_ink() && (is_label || node.layer != 3)
                })
                .collect();
            let bounds = if let Shape::Point(point) = shape {
                if graphics.is_empty() {
                    return Err(msg::arrange_unavailable(name));
                }
                let (x, y) = frame.project(point);
                [x, y, x, y]
            } else {
                graphics
                    .iter()
                    .map(|node| node.paint_bounds())
                    .reduce(union)
                    .ok_or_else(|| msg::arrange_unavailable(name))?
            };
            if !bounds.iter().all(|x| x.is_finite()) {
                return Err(msg::arrange_unavailable(name));
            }
            let mut roots = Vec::new();
            let offset = if is_label {
                // A legend's row anchors are relative to its group center;
                // subtracting any row's anchor gives the same group offset.
                let label = graphics
                    .iter()
                    .find(|node| node.label().is_some())
                    .ok_or_else(|| msg::arrange_unavailable(name))?;
                let (_, anchor) = label.label().expect("label with anchor");
                let b = label.paint_bounds();
                Some((
                    b[0].midpoint(b[2]) - anchor.0,
                    b[1].midpoint(b[3]) - anchor.1,
                ))
            } else {
                let closure = self.closure(std::slice::from_ref(name), true)?;
                self.check_rigid_closure(&closure)?;
                for input in self.decls.iter().filter(|d| closure.contains(&d.name)) {
                    self.editable(&input.name)?;
                    if matches!(input.kind, Kind::Point(..)) {
                        if !all_roots.insert(input.name.clone()) {
                            return Err(msg::arrange_shared(&input.name));
                        }
                        roots.push(input.name.clone());
                    }
                }
                if roots.is_empty() {
                    return Err(msg::arrange_unavailable(name));
                }
                None
            };
            list.push(Target {
                name: name.clone(),
                id: item.id,
                bounds,
                point: if let Shape::Point(point) = shape {
                    Some(point)
                } else {
                    None
                },
                offset,
                roots,
            });
        }
        // All-point arrangements can use world coordinates directly. This
        // avoids unnecessary projection round trips in editable free points.
        let world_points = list.iter().all(|target| target.point.is_some());
        if world_points {
            for target in &mut list {
                let (x, y) = target.point.expect("point target");
                target.bounds = [x, -y, x, -y];
            }
        }
        let axis = mode.axis();
        let desired: Vec<_> = if mode.distribute() {
            list.sort_by(|a, b| {
                mode.position(a.bounds)
                    .total_cmp(&mode.position(b.bounds))
                    .then(a.id.cmp(&b.id))
            });
            let first = list.first().expect("selected targets").bounds;
            let last = list.last().expect("selected targets").bounds;
            let steps = (list.len() - 1) as f64;
            if mode.gaps() {
                // Keep outer objects in position. The remaining extent is
                // divided evenly between painted edges rather than centers.
                let widths: Vec<_> = list
                    .iter()
                    .map(|target| target.bounds[axis + 2] - target.bounds[axis])
                    .collect();
                let span = last[axis + 2] - first[axis];
                let gap = (span - widths.iter().sum::<f64>()) / steps;
                if !gap.is_finite() || gap < -1e-9 {
                    return Err(msg::arrange_no_space().into());
                }
                let gap = gap.max(0.);
                let mut left = first[axis + 2] + gap;
                list.iter()
                    .enumerate()
                    .map(|(i, target)| {
                        if i == 0 || i + 1 == list.len() {
                            mode.position(target.bounds)
                        } else {
                            let width = widths[i];
                            let center = left + width / 2.;
                            left += width + gap;
                            center
                        }
                    })
                    .collect()
            } else {
                let first = mode.position(first);
                let last = mode.position(last);
                list.iter()
                    .enumerate()
                    .map(|(i, target)| {
                        if i == 0 || i + 1 == list.len() {
                            mode.position(target.bounds)
                        } else {
                            first + (last - first) * (i as f64 / steps)
                        }
                    })
                    .collect()
            }
        } else {
            let total = list
                .iter()
                .map(|target| target.bounds)
                .reduce(union)
                .expect("selected targets");
            let desired = mode.position(total);
            vec![desired; list.len()]
        };
        let unchanged =
            |target: &Target, desired: f64| (desired - mode.position(target.bounds)).abs() <= 1e-9;
        if list
            .iter()
            .zip(&desired)
            .all(|(target, desired)| unchanged(target, *desired))
        {
            return Ok(());
        }
        let mut changed = Vec::new();
        for (target, desired) in list.into_iter().zip(desired) {
            let delta = if unchanged(&target, desired) {
                0.
            } else {
                desired - mode.position(target.bounds)
            };
            if let Some((x, y)) = target.offset {
                // Freeze the reference labels too: otherwise their automatic
                // placement may change after the other labels move.
                let index = self.editable(&target.name)?;
                let offset = if axis == 0 {
                    (x + delta, y)
                } else {
                    (x, y + delta)
                };
                self.decls[index].check_label(Some(offset))?;
                self.item_mut(&target.name)?.offset = Some(offset);
                continue;
            }
            if delta == 0. {
                continue;
            }
            let unit = if world_points { 1. } else { frame.scale };
            for root in target.roots {
                let index = self.index(&root)?;
                let Kind::Point(x, y) = self.decls[index].kind else {
                    unreachable!()
                };
                let point = if world_points && root == target.name {
                    if axis == 0 {
                        (desired, y)
                    } else {
                        (x, -desired)
                    }
                } else if axis == 0 {
                    (x + delta / unit, y)
                } else {
                    (x, y - delta / unit)
                };
                if syntax::move_point(
                    &mut self.doc.source,
                    &mut self.locations,
                    index,
                    &mut self.decls[index],
                    point,
                )? {
                    changed.push(index);
                }
            }
        }
        if !changed.is_empty() {
            self.doc.frame = Some(frame);
            self.geometry.move_points(&changed, &self.decls);
        }
        Ok(())
    }
}
