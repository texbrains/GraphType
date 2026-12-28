//! Spatial queries for point labels in page coordinates.
use crate::Point;

pub(crate) type Bounds = [f64; 4];

pub(crate) fn around((x, y): Point, radius: f64) -> Bounds {
    [x - radius, y - radius, x + radius, y + radius]
}

pub(crate) fn overlaps(a: Bounds, b: Bounds) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

#[derive(Clone, Copy)]
pub(crate) enum Obstacle {
    Edge(Point, Point),
    Ring(Point, f64),
    Dot(Point, f64),
}

impl Obstacle {
    fn clearance(&self, (x, y): Point, limit: f64) -> f64 {
        match *self {
            Self::Dot((a, b), r) => {
                // A point outside this square cannot reduce the current clearance.
                let dx = (x - a).abs();
                let dy = (y - b).abs();
                if dx >= limit + r || dy >= limit + r {
                    return limit;
                }
                dx.hypot(dy) - r
            }
            Self::Ring((a, b), r) => ((x - a).hypot(y - b) - r).abs(),
            Self::Edge((a, b), (c, d)) => {
                let (u, v) = (c - a, d - b);
                let t = ((x - a) * u + (y - b) * v) / (u * u + v * v);
                let t = t.clamp(0.0, 1.0);
                let (dx, dy) = (x - a - u * t, y - b - v * t);
                if dx.abs() >= limit || dy.abs() >= limit {
                    return limit;
                }
                dx.hypot(dy)
            }
        }
    }
}

const MAX_GAP: f64 = 58.;
const PADDING: f64 = 4.;

// Clamp off-page geometry to the edge cells. This keeps the index bounded
// and preserves intersections even for candidates beyond the page.
const COLUMNS: usize = 15;
const ROWS: usize = 10;

fn cells([x1, y1, x2, y2]: Bounds) -> impl Iterator<Item = usize> {
    let column = |x: f64| ((x / 60.) as usize).min(COLUMNS - 1);
    let row = |y: f64| ((y / 64.) as usize).min(ROWS - 1);
    (row(y1)..=row(y2)).flat_map(move |j| (column(x1)..=column(x2)).map(move |i| j * COLUMNS + i))
}

pub(crate) struct Obstacles {
    tiles: [Vec<Obstacle>; COLUMNS * ROWS],
    wide: Vec<Obstacle>,
}

impl Obstacles {
    pub(crate) fn new() -> Self {
        Self {
            tiles: std::array::from_fn(|_| Vec::new()),
            wide: Vec::new(),
        }
    }

    pub(crate) fn insert(&mut self, item: Obstacle, bounds: Bounds) {
        // Large arcs and edges stay in one list instead of crossing many tiles.
        if bounds[2] - bounds[0] > 120. || bounds[3] - bounds[1] > 128. {
            self.wide.push(item);
        } else {
            for i in cells(bounds) {
                self.tiles[i].push(item);
            }
        }
    }

    fn near(&self, bounds: Bounds) -> impl Iterator<Item = &Obstacle> {
        cells(bounds)
            .flat_map(|i| self.tiles[i].iter())
            .chain(&self.wide)
    }
}

pub(crate) fn search_area(point: Point, radius: f64) -> Bounds {
    // Farthest candidate plus the clearance threshold.
    around(point, 2. * radius + MAX_GAP + PADDING)
}

/// Start from a direction defined by the construction, independent of drag history.
pub(crate) fn label_position(
    (x, y): Point,
    radius: f64,
    angle: f64,
    obstacles: &Obstacles,
) -> Point {
    let mut best = (x, y);
    let mut score = f64::NEG_INFINITY;
    for gap in [15.0, 36.0, MAX_GAP] {
        'candidate: for i in 0..16 {
            let step = if i % 2 == 0 { i / 2 } else { -(i + 1) / 2 };
            let (sin, cos) = (angle + f64::from(step) * std::f64::consts::FRAC_PI_8).sin_cos();
            let px = x + cos * (radius + gap);
            let py = y + sin * (radius + gap);
            let margin = px.min(900.0 - px).min(py).min(640.0 - py);
            let mut clearance = margin.min(radius + PADDING);
            for item in obstacles.near(around((px, py), radius + PADDING)) {
                if clearance <= score {
                    continue 'candidate;
                }
                clearance = clearance.min(item.clearance((px, py), clearance));
            }
            if clearance >= radius + PADDING {
                return (px, py);
            }
            if clearance > score {
                score = clearance;
                best = (px, py);
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    label_position(p, radius, 0., &grid),
                    label_position(p, radius, 0., &exhaustive)
                );
            }
        }
    }

    #[test]
    fn labels_keep_clear_of_page_edges_points_and_strokes() {
        let point = (870., 320.);
        let obstacles = [
            Obstacle::Dot(point, 8.),
            Obstacle::Dot((840., 320.), 16.),
            Obstacle::Edge((810., 320.), (895., 320.)),
            Obstacle::Ring((870., 230.), 60.),
        ];
        let radius = 15.;
        let mut index = Obstacles::new();
        index.insert(obstacles[0], around(point, 8.));
        index.insert(obstacles[1], around((840., 320.), 16.));
        index.insert(obstacles[2], [810., 320., 895., 320.]);
        index.insert(obstacles[3], around((870., 230.), 60.));
        let (x, y) = label_position(point, radius, 0., &index);
        assert!(x + radius <= 900.);
        assert!(obstacles
            .iter()
            .all(|o| o.clearance((x, y), f64::INFINITY) >= radius + 4.));
    }
}
