//! Scientific annotations share the regular label cache and page primitives.
//! Every part carries the owner's identity and a stable local slot for IPC.
use super::{label_layout::typeset, DisplayList, Graphic, Ink, InkKind, Placement};
use crate::{
    labels::Content,
    messages as msg,
    paint::Paint,
    placement::{label_position, overlaps, Bounds, Obstacle, Obstacles},
    text::Block,
    Declaration, Frame, Item, Kind, Point, Scene, Shape, Style,
};
use std::sync::Arc;

// The lower 33 bits still hold the u32 owner and the mark/label bit.
pub(super) const FIRST_KEY: u64 = 1 << 33;

struct Chart<'a> {
    decl: &'a Declaration,
    item: &'a Item,
    order: usize,
    previous: Option<&'a DisplayList>,
    parts: Vec<(u64, Graphic)>,
    size: f64,
    unbounded: bool,
    math_font: crate::MathFont,
}

fn rectangle((x, y): Point, (w, h): Point) -> Bounds {
    [x - w, y - h, x + w, y + h]
}

fn size(ink: &Ink) -> Point {
    let InkKind::Label { size, .. } = ink.kind else {
        unreachable!("measured label")
    };
    size
}

// Values are multiples of 1, 2 or 5 times a power of ten. Use a bounded
// integer loop rather than adding a tiny float to a large origin.
fn ticks([a, b]: [f64; 2], intervals: usize) -> Vec<(f64, String)> {
    let (lo, hi) = (a.min(b), a.max(b));
    let raw = (hi - lo) / intervals as f64;
    let decade = 10_f64.powf(raw.log10().floor());
    let step = [1., 2., 5., 10.]
        .map(|n| n * decade)
        .into_iter()
        .find(|s| *s >= raw)
        .unwrap_or(raw);
    let mut result = Vec::new();
    let first = (lo / step - 1e-10).ceil();
    for i in 0..=intervals + 1 {
        let value = (first + i as f64) * step;
        let at = (value - a) / (b - a);
        if !(-1e-10..=1. + 1e-10).contains(&at) {
            continue;
        }
        let label = tick_text(value, step);
        if result.last().is_none_or(|(_, old)| *old != label) {
            result.push((at.clamp(0., 1.), label));
        }
    }
    if result.is_empty() {
        // A short interval between multiples still needs accurate endpoint values.
        for value in [lo, hi] {
            let label = if value == 0. {
                "0".into()
            } else if (1e-3..1e6).contains(&value.abs()) {
                value.to_string()
            } else {
                scientific(&format!("{value:e}"))
            };
            result.push(((value - a) / (b - a), label));
        }
    }
    result
}

fn tick_text(value: f64, step: f64) -> String {
    if value == 0. {
        return "0".into();
    }
    let digits = step.log10().floor();
    let exponent = value.abs().log10().floor();
    if !(-3.0..6.0).contains(&exponent) || digits < -6. {
        let precision = (exponent - digits).clamp(0., 16.) as usize;
        scientific(&format!("{value:.precision$e}"))
    } else {
        let precision = (-digits).max(0.) as usize;
        format!("{value:.precision$}")
    }
}

fn scientific(number: &str) -> String {
    let (fraction, power) = number.split_once('e').expect("scientific notation");
    format!(r"{fraction}\times 10^{{{power}}}")
}

impl Chart<'_> {
    fn key(&self, slot: usize, label: bool) -> u64 {
        (slot as u64 + 1) * FIRST_KEY + u64::from(self.item.id) * 2 + u64::from(label)
    }

    fn prior(&self, slot: usize, label: bool) -> Option<&Graphic> {
        self.previous?.nodes.get(&self.key(slot, label))
    }

    fn measure(&self, slot: usize, content: Content) -> Result<Arc<Ink>, String> {
        typeset(
            &self.decl.name,
            self.item,
            content,
            self.prior(slot, true),
            self.math_font,
        )
    }

    fn add(
        &mut self,
        slot: usize,
        ink: Arc<Ink>,
        bounds: Bounds,
        offset: Point,
        anchor: Option<Point>,
    ) {
        self.parts.push((
            self.key(slot, anchor.is_some()),
            Graphic {
                id: self.item.id,
                order: self.order,
                kind: self.decl.kind.appearance().0,
                locked: self.item.locked,
                layer: if anchor.is_some() { 3 } else { 1 },
                placement: anchor.map(|anchor| Placement {
                    anchor,
                    angle: 0.,
                    manual: self.item.offset,
                    measurement: None,
                }),
                bounds,
                ink,
                offset,
            },
        ));
    }

    fn label(&mut self, slot: usize, ink: Arc<Ink>, center: Point, anchor: Point) {
        let InkKind::Label {
            size: (w, h),
            baseline,
            ..
        } = ink.kind
        else {
            unreachable!("measured label")
        };
        let bounds = rectangle(center, (w / 2., h / 2.));
        let offset = (center.0 + baseline.0, center.1 + baseline.1);
        self.add(slot, ink, bounds, offset, Some(anchor));
    }

    fn strokes(
        &mut self,
        slot: usize,
        strokes: Vec<Vec<Point>>,
        color: &str,
        width: f64,
        style: Style,
    ) {
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for &(x, y) in strokes.iter().flatten() {
            bounds[0] = bounds[0].min(x - width / 2.);
            bounds[1] = bounds[1].min(y - width / 2.);
            bounds[2] = bounds[2].max(x + width / 2.);
            bounds[3] = bounds[3].max(y + width / 2.);
        }
        let prior = self.prior(slot, false).filter(|p| {
            p.name() == self.decl.name && p.ink.style == style && p.ink.color == color
                && matches!(&p.ink.body, Paint::Mark {strokes: old, width: w, ..} if old == &strokes && *w == width)
        });
        let ink = prior.map(|p| p.ink.clone()).unwrap_or_else(|| {
            Arc::new(Ink {
                name: self.decl.name.clone(),
                color: color.into(),
                style,
                body: Paint::Mark {
                    strokes,
                    width,
                    stroke: color.into(),
                },
                kind: InkKind::Chart,
            })
        });
        self.add(slot, ink, bounds, (0., 0.), None);
    }

    fn axis(&mut self, [a, b]: [Point; 2], range: [f64; 2], title: &Block) -> Result<(), String> {
        let delta = (b.0 - a.0, b.1 - a.1);
        let length = delta.0.hypot(delta.1);
        if !length.is_finite() || length == 0. {
            return Err(msg::point_projection(&self.decl.name));
        }
        let (u, v) = (delta.0 / length, delta.1 / length);
        // Numbers remain upright. Positive horizontal axes face down and
        // vertical axes face left, even if their declared range is reversed.
        let side = if u.abs() >= v.abs() {
            u.signum()
        } else {
            v.signum()
        };
        let normal = (-v * side, u * side);
        let project = |t: f64, d: f64| {
            (
                a.0 + t * delta.0 + d * normal.0,
                a.1 + t * delta.1 + d * normal.1,
            )
        };
        let mut count = (length / (3.1 * self.size)).clamp(1., 24.) as usize;
        let mut labels = Vec::new();
        loop {
            labels.clear();
            let mut right = f64::NEG_INFINITY;
            let mut overlap = false;
            for (at, value) in ticks(range, count) {
                let ink =
                    self.measure(labels.len() + 1, Content::Formula(value, self.size * 0.8))?;
                let (w, h) = size(&ink);
                let half = (w * u.abs() + h * v.abs()) / 2.;
                let along = if range[0] < range[1] { at } else { 1. - at };
                if along * length - half < right + 8. {
                    overlap = true;
                    break;
                }
                right = along * length + half;
                labels.push((at, ink));
            }
            if !overlap || count == 1 {
                break;
            }
            count = (count / 2).max(1);
        }
        let mut title = title.clone();
        title.size = self.size;
        title.rotation = if u < 0. { (-v).atan2(-u) } else { v.atan2(u) }.to_degrees();
        let title = self.measure(0, Content::Block(title))?;
        let across = |ink: &Ink| {
            let (w, h) = size(ink);
            w * v.abs() + h * u.abs()
        };
        let depth = labels.iter().map(|(_, ink)| across(ink)).fold(0., f64::max);
        let distance = 11. + depth + 8. + across(&title) / 2.;
        // Flip to the free side if the preferred title would leave the page.
        let margin = |d| {
            let (x, y) = project(0.5, d);
            let (w, h) = size(&title);
            (x.min(900. - x) - w / 2.).min(y.min(640. - y) - h / 2.)
        };
        let sign =
            if !self.unbounded && margin(distance) < 4. && margin(-distance) > margin(distance) {
                -1.
            } else {
                1.
            };
        self.label(0, title, project(0.5, sign * distance), project(0.5, 0.));
        let mut strokes = vec![vec![a, b]];
        for (i, (at, ink)) in labels.into_iter().enumerate() {
            let mut center = project(at, sign * (11. + across(&ink) / 2.));
            // Keep long endpoint numbers on the page without moving their ticks.
            // An off-page endpoint stays off the page during a drag.
            let (w, h) = size(&ink);
            if !self.unbounded
                && u.abs() >= v.abs()
                && (0.0..=900.).contains(&center.0)
                && w <= 892.
            {
                center.0 = center.0.clamp(4. + w / 2., 896. - w / 2.);
            } else if !self.unbounded
                && v.abs() > u.abs()
                && (0.0..=640.).contains(&center.1)
                && h <= 632.
            {
                center.1 = center.1.clamp(4. + h / 2., 636. - h / 2.);
            }
            strokes.push(vec![project(at, 0.), project(at, sign * 6.)]);
            self.label(i + 1, ink, center, project(at, 0.));
        }
        self.strokes(0, strokes, &self.item.color, 1.6, self.item.style.clone());
        Ok(())
    }

    fn coordinates(
        &mut self,
        coordinates: crate::plot::CoordinateSystem,
        frame: Frame,
    ) -> Result<(), String> {
        let [a, b] = coordinates.corners().map(|p| frame.project(p));
        let (left, right, top, bottom) = (a.0, b.0, b.1, a.1);
        let (w, h) = (right - left, bottom - top);
        if !w.is_finite() || w <= 0. || !h.is_finite() || h <= 0. {
            return Err(msg::point_projection(&self.decl.name));
        }
        let count = |span: f64| (span / (3.1 * self.size)).clamp(1., 24.) as usize;
        let x_ticks = ticks(coordinates.x_range, count(w));
        let y_ticks = ticks(coordinates.y_range, count(h));
        let mut grid = vec![vec![
            (left, top),
            (right, top),
            (right, bottom),
            (left, bottom),
            (left, top),
        ]];
        let mut axes = Vec::new();
        // The frame is a bounded plotting rectangle, not a fictitious axis.
        // Only draw the real axes where zero is inside the respective range.
        if coordinates.y_range[0] <= 0. && coordinates.y_range[1] >= 0. {
            let y = frame.project(coordinates.map((0., 0.))).1;
            if y.is_finite() {
                axes.push(vec![(left, y), (right, y)]);
            }
        }
        if coordinates.x_range[0] <= 0. && coordinates.x_range[1] >= 0. {
            let x = frame.project(coordinates.map((0., 0.))).0;
            if x.is_finite() {
                axes.push(vec![(x, top), (x, bottom)]);
            }
        }
        let mut label_bounds = Vec::new();
        let mut last = f64::NEG_INFINITY;
        for (i, (at, value)) in x_ticks.into_iter().enumerate() {
            let x = left + at * w;
            grid.push(vec![(x, top), (x, bottom)]);
            axes.push(vec![(x, bottom), (x, bottom + 5.)]);
            let ink = self.measure(i + 2, Content::Formula(value, self.size * 0.8))?;
            let (tw, th) = size(&ink);
            let center = (x, bottom + 8. + th / 2.);
            if x - tw / 2. >= last + 4. {
                last = x + tw / 2.;
                label_bounds.push(rectangle(center, (tw / 2., th / 2.)));
                self.label(i + 2, ink, center, (x, bottom));
            }
        }
        last = f64::NEG_INFINITY;
        for (i, (at, value)) in y_ticks.into_iter().enumerate() {
            let y = bottom - at * h;
            grid.push(vec![(left, y), (right, y)]);
            axes.push(vec![(left - 5., y), (left, y)]);
            let ink = self.measure(i + 34, Content::Formula(value, self.size * 0.8))?;
            let (tw, th) = size(&ink);
            let center = (left - 8. - tw / 2., y);
            let bounds = rectangle(center, (tw / 2., th / 2.));
            if at * h - th / 2. >= last + 4. && !label_bounds.iter().any(|&b| overlaps(b, bounds)) {
                last = at * h + th / 2.;
                self.label(i + 34, ink, center, (left, y));
            }
        }
        // Distinguish guide grid from axes and publication foreground ink.
        // Keeping grid guides out of obstacle avoidance avoids forcing every
        // ordinary point label away from an otherwise useful plot rectangle.
        let guide_style = Style {
            opacity: self.item.style.opacity,
            ..Style::default()
        };
        self.strokes(0, grid, "#d2d9e4", 0.8, guide_style);
        if !axes.is_empty() {
            self.strokes(
                1,
                axes,
                &self.item.color,
                self.decl.kind.default_width(),
                self.item.style.clone(),
            );
        }
        Ok(())
    }

    fn legend(
        &mut self,
        scene: &Scene,
        anchor: Point,
        series: &[String],
        rows: &[Block],
        obstacles: &Obstacles,
    ) -> Result<(), String> {
        let gap = self.size * 0.5;
        let line = self.size * 1.6;
        let mut measured = Vec::new();
        let (mut width, mut height) = (0_f64, 0_f64);
        for (i, row) in rows.iter().enumerate() {
            let mut row = row.clone();
            row.size = self.size;
            let ink = self.measure(i, Content::Block(row))?;
            let (w, h) = size(&ink);
            let series_item = &scene.doc.objects[&series[i]];
            let stroke = series_item.style.width.unwrap_or_else(|| {
                let index = scene.geometry.index(&series[i]).expect("resolved series");
                scene.decls[index].kind.default_width()
            });
            let h = h.max(stroke);
            width = width.max(line + gap + w);
            measured.push((ink, series_item, stroke, height + h / 2.));
            height += h + gap;
        }
        let half = (width / 2., (height - gap) / 2.);
        let (x, y) = match self.item.offset {
            Some((dx, dy)) => (anchor.0 + dx, anchor.1 + dy),
            None => label_position(
                anchor,
                half.0.hypot(half.1),
                Some(half),
                if anchor.0 < 450. {
                    0.
                } else {
                    std::f64::consts::PI
                },
                obstacles,
            ),
        };
        for (i, (ink, series, stroke, center)) in measured.into_iter().enumerate() {
            let dx = -half.0 + line + gap + size(&ink).0 / 2.;
            let dy = -half.1 + center;
            // Row-relative anchors let the desktop start a group drag on any row.
            self.label(i, ink, (x + dx, y + dy), (anchor.0 + dx, anchor.1 + dy));
            let style = Style {
                dash: series.style.dash,
                opacity: self.item.style.opacity,
                ..Style::default()
            };
            self.strokes(
                i,
                vec![vec![(x - half.0, y + dy), (x - half.0 + line, y + dy)]],
                &series.color,
                stroke,
                style,
            );
        }
        Ok(())
    }
}

pub(super) fn draw(
    scene: &Scene,
    order: usize,
    shape: Shape,
    frame: Frame,
    previous: Option<&DisplayList>,
    obstacles: &mut Obstacles,
) -> Result<Vec<(u64, Graphic)>, String> {
    let decl = &scene.decls[order];
    let item = &scene.doc.objects[&decl.name];
    let mut chart = Chart {
        decl,
        item,
        order,
        previous,
        parts: Vec::new(),
        unbounded: obstacles.unbounded,
        math_font: scene.doc.math_font,
        size: item
            .style
            .font_size
            .or_else(|| decl.kind.default_font_size())
            .expect("chart font"),
    };
    match (&decl.kind, shape) {
        (Kind::Axis { range, title, .. }, Shape::Segment(points)) => {
            chart.axis(points.map(|p| frame.project(p)), *range, title)?
        }
        (Kind::Coordinates { .. }, Shape::Coordinates(coordinates)) => {
            chart.coordinates(coordinates, frame)?
        }
        (Kind::Legend { inputs, rows }, Shape::Formula(p)) => {
            chart.legend(scene, frame.project(p), &inputs[1..], rows, obstacles)?
        }
        _ => unreachable!("compiled chart"),
    }
    for (key, part) in &chart.parts {
        if !part.bounds.iter().all(|x| x.is_finite()) {
            return Err(msg::point_projection(&decl.name));
        }
        if let Paint::Mark { strokes, .. } = &part.ink.body {
            if matches!(decl.kind, Kind::Coordinates { .. }) && *key == chart.key(0, false) {
                continue;
            }
            for s in strokes {
                for edge in s.windows(2) {
                    obstacles.insert(
                        Obstacle::Edge(edge[0], edge[1], part.ink.body.width() / 2.),
                        part.bounds,
                    );
                }
            }
        } else {
            let [l, t, r, b] = part.bounds;
            obstacles.insert(
                Obstacle::Block((l.midpoint(r), t.midpoint(b)), ((r - l) / 2., (b - t) / 2.)),
                part.bounds,
            );
        }
    }
    Ok(chart.parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_ticks_cross_zero_and_reverse_without_accumulated_error() {
        let original = ticks([-0.3, 0.3], 6);
        assert_eq!(
            original
                .iter()
                .map(|(_, label)| label.as_str())
                .collect::<Vec<_>>(),
            ["-0.3", "-0.2", "-0.1", "0", "0.1", "0.2", "0.3"]
        );
        for ((t, text), (reverse, other)) in original.into_iter().zip(ticks([0.3, -0.3], 6)) {
            assert_eq!(text, other);
            assert!((t + reverse - 1.).abs() < 1e-10);
        }
    }

    #[test]
    fn tiny_and_extreme_scales_return_finite_positions() {
        assert_eq!(ticks([0., 1e-8], 2)[1].1, r"5\times 10^{-9}");
        for range in [[0., f64::from_bits(1)], [1e307, 1e308], [1e16, 1e16 + 2.]] {
            let values = ticks(range, 10);
            assert!(!values.is_empty());
            assert!(values.iter().all(|(t, _)| (0.0..=1.).contains(t)));
            assert!(values.windows(2).all(|pair| pair[0].1 != pair[1].1));
        }
    }
}
