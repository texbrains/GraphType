//! Spatial queries for labels in page coordinates.
use crate::Point;
use std::collections::HashSet;

pub(crate) type Bounds = [f64; 4];

pub(crate) fn around((x, y): Point, radius: f64) -> Bounds {
    [x - radius, y - radius, x + radius, y + radius]
}

pub(crate) fn overlaps(a: Bounds, b: Bounds) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

#[derive(Clone, Copy)]
pub(crate) enum Obstacle {
    Edge(Point, Point, f64), // Half the stroke width extends beyond the centerline.
    Line(Point, Point, f64), // Origin and normalized direction, no endpoints.
    Ring(Point, f64, f64),
    Dot(Point, f64),
    Block(Point, Point), // Center and half extents after rotation.
}

impl Obstacle {
    fn clearance(&self, (x, y): Point, limit: f64) -> f64 {
        match *self {
            Self::Block((a, b), half) => capped_box_distance(x - a, y - b, half, 0., limit),
            Self::Dot((a, b), r) => bounded_distance(x - a, y - b, r, limit),
            Self::Ring((a, b), r, pad) => {
                let (dx, dy) = (x - a, y - b);
                let reach = limit + pad;
                if reach <= 0. {
                    return limit;
                }
                let squared = dx * dx + dy * dy;
                let outside = r + reach;
                let inside = r - reach;
                if squared.is_finite()
                    && (squared >= outside * outside
                        || (inside >= 0. && squared <= inside * inside))
                {
                    limit
                } else {
                    (distance2d(dx, dy) - r).abs() - pad
                }
            }
            Self::Line((a, b), (u, v), pad) => {
                ((x - a) * v - (y - b) * u).abs().min(limit + pad) - pad
            }
            Self::Edge((a, b), (c, d), pad) => {
                let reach = limit + pad;
                if reach <= 0.
                    || (a.min(c) - x).max(x - a.max(c)) >= reach
                    || (b.min(d) - y).max(y - b.max(d)) >= reach
                {
                    return limit;
                }
                let (u, v) = (c - a, d - b);
                let t = ((x - a) * u + (y - b) * v) / (u * u + v * v);
                let t = t.clamp(0.0, 1.0);
                let (dx, dy) = (x - a - u * t, y - b - v * t);
                bounded_distance(dx, dy, pad, limit)
            }
        }
    }

    fn block_clearance(&self, (x, y): Point, half: Point, limit: f64) -> f64 {
        let (w, h) = half;
        match *self {
            Self::Dot((a, b), r) => capped_box_distance(x - a, y - b, half, r, limit),
            Self::Block((a, b), (u, v)) => {
                capped_box_distance(x - a, y - b, (w + u, h + v), 0., limit)
            }
            Self::Ring((a, b), r, pad) => {
                let (dx, dy) = ((x - a).abs(), (y - b).abs());
                // The box can lie entirely inside the ring or entirely outside.
                let reach = limit + pad;
                let (near_x, near_y) = ((dx - w).max(0.), (dy - h).max(0.));
                let (far_x, far_y) = (dx + w, dy + h);
                let outside = r + reach;
                let inside = r - reach;
                if reach > 0.
                    && ((outside >= 0.
                        && (near_x * near_x + near_y * near_y).is_finite()
                        && near_x * near_x + near_y * near_y >= outside * outside)
                        || (inside >= 0.
                            && (far_x * far_x + far_y * far_y).is_finite()
                            && far_x * far_x + far_y * far_y <= inside * inside))
                {
                    return limit;
                }
                (r - distance2d(far_x, far_y)).max(box_distance(dx, dy, half) - r) - pad
            }
            Self::Line((a, b), (u, v), pad) => {
                ((x - a) * v - (y - b) * u).abs() - w * v.abs() - h * u.abs() - pad
            }
            Self::Edge((a, b), (c, d), pad) => {
                // Separating axes of a segment and an axis-aligned rectangle.
                let (u, v) = (c - a, d - b);
                let along_x = (a.min(c) - x).max(x - a.max(c)) - w;
                let along_y = (b.min(d) - y).max(y - b.max(d)) - h;
                if along_x.max(along_y) >= limit + pad {
                    return limit;
                }
                let normal = ((u * (y - b) - v * (x - a)).abs() - v.abs() * w - u.abs() * h)
                    / distance2d(u, v);
                along_x.max(along_y).max(normal) - pad
            }
        }
    }
}

// Candidate clearances are capped by the paper margins. Compare squares first
// so distant obstacles do not require a square root or a scaled hypot.
fn bounded_distance(dx: f64, dy: f64, pad: f64, limit: f64) -> f64 {
    let reach = limit + pad;
    let squared = dx * dx + dy * dy;
    if reach <= 0. || squared >= reach * reach {
        limit
    } else {
        squared.sqrt() - pad
    }
}

// Page coordinates normally have a modest magnitude. Avoid the general-purpose
// scaled hypot in the hot loop while retaining it for extreme input magnitudes.
fn distance2d(x: f64, y: f64) -> f64 {
    let sum = x * x + y * y;
    if sum.is_finite() && sum >= f64::MIN_POSITIVE {
        sum.sqrt()
    } else {
        x.hypot(y)
    }
}

fn box_distance(x: f64, y: f64, (w, h): Point) -> f64 {
    let (dx, dy) = (x.abs() - w, y.abs() - h);
    if dx <= 0. || dy <= 0. {
        dx.max(dy)
    } else {
        distance2d(dx, dy)
    }
}

fn capped_box_distance(x: f64, y: f64, (w, h): Point, pad: f64, limit: f64) -> f64 {
    let (dx, dy) = (x.abs() - w, y.abs() - h);
    if dx <= 0. || dy <= 0. {
        (dx.max(dy) - pad).min(limit)
    } else {
        bounded_distance(dx, dy, pad, limit)
    }
}

const MAX_GAP: f64 = 58.;
const PADDING: f64 = 4.;

// Clamp off-page geometry to the edge cells. This keeps the index bounded
// and preserves intersections even for candidates beyond the page.
const COLUMNS: usize = 15;
const ROWS: usize = 10;

#[derive(Clone, Copy)]
struct TileRange {
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
}

fn tiles([x1, y1, x2, y2]: Bounds) -> TileRange {
    let column = |x: f64| ((x / 60.) as usize).min(COLUMNS - 1);
    let row = |y: f64| ((y / 64.) as usize).min(ROWS - 1);
    TileRange {
        x0: column(x1),
        x1: column(x2),
        y0: row(y1),
        y1: row(y2),
    }
}

impl TileRange {
    fn columns(self) -> u16 {
        ((1_u16 << (self.x1 + 1)) - 1) ^ ((1_u16 << self.x0) - 1)
    }
}

#[derive(Clone, Copy)]
struct Indexed {
    obstacle: Obstacle,
    columns: u16,
    first_row: usize,
}

pub(crate) struct Obstacles {
    rows: [Vec<Indexed>; ROWS],
    wide: Vec<Obstacle>,
    // Large finite shapes often coincide in periodic/deep constructions.
    // Exact bitwise equality is enough; do not merge merely nearby shapes.
    wide_geometry: HashSet<[u64; 6]>,
    pub(crate) unbounded: bool,
}

impl Obstacles {
    pub(crate) fn new() -> Self {
        Self {
            rows: std::array::from_fn(|_| Vec::new()),
            wide: Vec::new(),
            wide_geometry: HashSet::new(),
            unbounded: false,
        }
    }

    pub(crate) fn insert(&mut self, item: Obstacle, bounds: Bounds) {
        if matches!(item, Obstacle::Line(..))
            || bounds[2] - bounds[0] > 120.
            || bounds[3] - bounds[1] > 128.
        {
            let key = match item {
                Obstacle::Ring((x, y), radius, stroke) => Some([
                    0,
                    x.to_bits(),
                    y.to_bits(),
                    radius.to_bits(),
                    stroke.to_bits(),
                    0,
                ]),
                Obstacle::Edge((x, y), (u, v), stroke) => Some([
                    1,
                    x.to_bits(),
                    y.to_bits(),
                    u.to_bits(),
                    v.to_bits(),
                    stroke.to_bits(),
                ]),
                Obstacle::Line((x, y), (u, v), stroke) => Some([
                    2,
                    x.to_bits(),
                    y.to_bits(),
                    u.to_bits(),
                    v.to_bits(),
                    stroke.to_bits(),
                ]),
                _ => None,
            };
            if key.is_none_or(|key| self.wide_geometry.insert(key)) {
                self.wide.push(item);
            }
        } else {
            let range = tiles(bounds);
            let indexed = Indexed {
                obstacle: item,
                columns: range.columns(),
                first_row: range.y0,
            };
            for row in &mut self.rows[range.y0..=range.y1] {
                row.push(indexed);
            }
        }
    }

    fn near(&self, bounds: Bounds) -> impl Iterator<Item = &Obstacle> {
        // Each obstacle occurs once per row, not once per tile. An inexpensive
        // column bitmask keeps horizontal filtering equivalent to the old grid.
        // Visit the first shared row only, with recent labels first.
        let range = tiles(bounds);
        let columns = range.columns();
        (range.y0..=range.y1)
            .flat_map(move |row| {
                self.rows[row].iter().rev().filter_map(move |item| {
                    (item.columns & columns != 0 && row == item.first_row.max(range.y0))
                        .then_some(&item.obstacle)
                })
            })
            .chain(self.wide.iter().rev())
    }

    pub(crate) fn fits(&self, (x, y): Point, (w, h): Point) -> bool {
        (self.unbounded || (x.min(900. - x) >= w + PADDING && y.min(640. - y) >= h + PADDING))
            && self
                .near(around((x, y), w.hypot(h) + PADDING))
                .all(|o| o.block_clearance((x, y), (w, h), PADDING) >= PADDING)
    }
}

pub(crate) fn search_area(point: Point, radius: f64) -> Bounds {
    // Farthest candidate plus the clearance threshold.
    around(point, 2. * radius + MAX_GAP + PADDING)
}

/// Start from a direction defined by the construction, independent of drag history.
pub(crate) fn label_position(
    anchor: Point,
    radius: f64,
    block: Option<Point>,
    angle: f64,
    obstacles: &Obstacles,
) -> Point {
    label_position_with_hint(anchor, radius, block, angle, obstacles, None)
}

// The previous frame can suggest a good direction. It provides only a lower
// bound for the optimal score: every earlier tied candidate still wins, and
// all possible better candidates are considered exactly as in a cold search.
pub(crate) fn label_position_with_hint(
    (x, y): Point,
    radius: f64,
    block: Option<Point>,
    angle: f64,
    obstacles: &Obstacles,
    hint: Option<Point>,
) -> Point {
    let required = if block.is_some() {
        PADDING
    } else {
        PADDING + radius
    };
    let directions: [(f64, f64, f64); 16] = std::array::from_fn(|i| {
        let i = i as i32;
        let step = if i % 2 == 0 { i / 2 } else { -(i + 1) / 2 };
        let (sin, cos) = (angle + f64::from(step) * std::f64::consts::FRAC_PI_8).sin_cos();
        let reach = match block {
            Some((w, h)) => (w / cos.abs()).min(h / sin.abs()).min(radius),
            None => radius,
        };
        (sin, cos, reach)
    });
    let candidate = |i: usize| {
        let (sin, cos, reach) = directions[i % 16];
        let gap = [15.0, 36.0, MAX_GAP][i / 16];
        (x + cos * (reach + gap), y + sin * (reach + gap))
    };
    let guessed = hint.map(|(hx, hy)| {
        (0..48)
            .map(|i| {
                let (px, py) = candidate(i);
                (i, (hx - px).powi(2) + (hy - py).powi(2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
            .expect("candidate directions")
    });
    let mut best = (x, y);
    let mut best_index = usize::MAX;
    let mut score = f64::NEG_INFINITY;
    // Seed from the hint, then visit canonical candidate order. No hysteresis.
    'candidate: for i in guessed.into_iter().chain(0..48) {
        if i == best_index {
            continue;
        }
        if score >= required && i > best_index {
            break;
        }
        let (px, py) = candidate(i);
        let reject = |clearance: f64| {
            clearance < score
                || (clearance == score && (score == f64::NEG_INFINITY || i >= best_index))
        };
        let mut clearance = if obstacles.unbounded {
            required
        } else {
            match block {
                Some((w, h)) => (px.min(900. - px) - w).min(py.min(640. - py) - h),
                None => px.min(900. - px).min(py).min(640. - py),
            }
            .min(required)
        };
        if reject(clearance) {
            continue;
        }
        for item in obstacles.near(around((px, py), radius + PADDING)) {
            let distance = match block {
                Some(half) => item.block_clearance((px, py), half, clearance),
                None => item.clearance((px, py), clearance),
            };
            clearance = clearance.min(distance);
            if reject(clearance) {
                continue 'candidate;
            }
        }
        if !reject(clearance) {
            score = clearance;
            best = (px, py);
            best_index = i;
        }
        // Without a hint the first qualifying candidate is canonical. With a
        // hint, the canonical scan still needs to rule out earlier candidates.
        if clearance >= required && Some(i) != guessed {
            break;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiled_obstacle_is_visited_once_for_a_multicell_query() {
        let mut obstacles = Obstacles::new();
        obstacles.insert(Obstacle::Dot((60., 64.), 10.), [50., 54., 70., 74.]);
        for bounds in [
            [0., 0., 120., 128.],
            [61., 65., 70., 74.],
            [0., 60., 70., 64.],
        ] {
            assert_eq!(obstacles.near(bounds).count(), 1);
        }
    }

    #[test]
    fn capped_ring_and_rect_clearance_match_uncapped_geometry() {
        let ring = Obstacle::Ring((12., -3.), 50., 1.5);
        for x in [-120., -40., 0., 12., 47., 61., 70., 120.] {
            for y in [-70., -3., 0., 20., 51.] {
                let (dx, dy) = (x - 12_f64, y + 3_f64);
                for limit in [-15., -1., 0., 4., 40.] {
                    let expected = (dx.hypot(dy) - 50.).abs() - 1.5;
                    assert!(
                        (ring.clearance((x, y), limit).min(limit) - expected.min(limit)).abs()
                            < 1e-12
                    );
                    for (w, h) in [(1., 1.), (3., 15.), (25., 8.)] {
                        let (a, b) = (dx.abs(), dy.abs());
                        let expected = (50. - (a + w).hypot(b + h))
                            .max(box_distance(a, b, (w, h)) - 50.)
                            - 1.5;
                        assert!(
                            (ring.block_clearance((x, y), (w, h), limit).min(limit)
                                - expected.min(limit))
                            .abs()
                                < 1e-12
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn tile_boundaries_and_off_page_marks_match_an_exhaustive_search() {
        let mut grid = Obstacles::new();
        let mut exhaustive = Obstacles::new();
        for x in [-30., 0., 60., 120., 840., 900., 950.] {
            for y in [-10., 64., 128., 640., 710.] {
                let dot = Obstacle::Dot((x, y), 16.);
                grid.insert(dot, around((x, y), 16.));
                exhaustive.wide.push(dot);
            }
        }
        for p in [
            (-5., 30.),
            (60., 64.),
            (90., 97.),
            (876., 620.),
            (920., 665.),
        ] {
            for radius in [8., 24., 72.] {
                assert_eq!(
                    label_position(p, radius, None, 0., &grid),
                    label_position(p, radius, None, 0., &exhaustive)
                );
            }
        }
    }

    #[test]
    fn duplicate_wide_obstacles_do_not_change_canonical_label_positions() {
        let mut compact = Obstacles::new();
        let mut exhaustive = Obstacles::new();
        for _ in 0..32 {
            for (item, bounds) in [
                (
                    Obstacle::Ring((410., 300.), 220., 2.),
                    [188., 78., 632., 522.],
                ),
                (
                    Obstacle::Ring((440., 300.), 220., 2.),
                    [218., 78., 662., 522.],
                ),
                (
                    Obstacle::Edge((0., 270.), (900., 330.), 2.),
                    [-2., 268., 902., 332.],
                ),
                (
                    Obstacle::Line((0., 200.), (1., 0.), 2.),
                    [0., 198., 900., 202.],
                ),
            ] {
                compact.insert(item, bounds);
                exhaustive.wide.push(item);
            }
        }
        assert_eq!(compact.wide.len(), 4);
        for anchor in [(200., 100.), (440., 300.), (860., 320.), (-15., 310.)] {
            for radius in [8., 24., 72.] {
                for block in [None, Some((radius * 0.5, radius * 0.6))] {
                    assert_eq!(
                        label_position(anchor, radius, block, 0., &compact),
                        label_position(anchor, radius, block, 0., &exhaustive)
                    );
                }
            }
        }
    }

    #[test]
    fn hinted_placement_matches_cold_search_even_with_stale_hints() {
        let mut index = Obstacles::new();
        for i in 0..80 {
            let p = (380. + f64::from(i % 10) * 9., 250. + f64::from(i / 10) * 8.);
            index.insert(Obstacle::Dot(p, 7.), around(p, 7.));
            if i % 8 == 0 {
                index.insert(
                    Obstacle::Block(p, (13., 5.)),
                    [p.0 - 13., p.1 - 5., p.0 + 13., p.1 + 5.],
                );
            }
        }
        index.insert(
            Obstacle::Ring((440., 300.), 65., 2.),
            around((440., 300.), 67.),
        );
        index.insert(
            Obstacle::Edge((0., 270.), (900., 330.), 2.),
            [0., 268., 900., 332.],
        );
        for p in [
            (440., 300.),
            (380., 250.),
            (450., 350.),
            (5., 5.),
            (899., 639.),
        ] {
            for angle in [0., 0.3, -1.1, std::f64::consts::PI] {
                for block in [None, Some((18., 8.))] {
                    let radius = 20.;
                    let cold = label_position(p, radius, block, angle, &index);
                    for hint in [
                        cold,
                        (p.0 - 65., p.1 + 12.),
                        (p.0 + 35., p.1 - 20.),
                        (0., 0.),
                    ] {
                        assert_eq!(
                            label_position_with_hint(p, radius, block, angle, &index, Some(hint)),
                            cold
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn labels_keep_clear_of_page_edges_points_and_strokes() {
        let point = (870., 320.);
        let obstacles = [
            Obstacle::Dot(point, 8.),
            Obstacle::Dot((840., 320.), 16.),
            Obstacle::Edge((810., 320.), (895., 320.), 2.),
            Obstacle::Ring((870., 230.), 60., 2.),
        ];
        let radius = 15.;
        let mut index = Obstacles::new();
        index.insert(obstacles[0], around(point, 8.));
        index.insert(obstacles[1], around((840., 320.), 16.));
        index.insert(obstacles[2], [810., 320., 895., 320.]);
        index.insert(obstacles[3], around((870., 230.), 60.));
        let (x, y) = label_position(point, radius, None, 0., &index);
        assert!(x + radius <= 900.);
        assert!(obstacles
            .iter()
            .all(|o| o.clearance((x, y), f64::INFINITY) >= radius + 4.));
    }
}
