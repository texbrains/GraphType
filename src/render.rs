//! World-space constructions, a fixed camera while dragging, and a single SVG for preview and export.

use crate::{Frame, Point, Scene, Shape};
use typeset::render::{render_engine_svg, EngineSvgOptions};

pub struct Picture {
    pub svg: String,
    pub warnings: Vec<String>,
    pub frame: Frame,
    pub points: Vec<Handle>,
}

#[derive(serde::Serialize)]
pub struct Handle {
    pub name: String,
    pub free: bool,
    pub x: f64,
    pub y: f64,
    pub px: f64,
    pub py: f64,
}

enum Obstacle {
    Edge(Point, Point),
    Ring(Point, f64),
    Dot(Point, f64),
}

impl Obstacle {
    fn clearance(&self, (x, y): Point) -> f64 {
        match *self {
            Self::Dot((a, b), r) => (x - a).hypot(y - b) - r,
            Self::Ring((a, b), r) => ((x - a).hypot(y - b) - r).abs(),
            Self::Edge((a, b), (c, d)) => {
                let (u, v) = (c - a, d - b);
                let t = ((x - a) * u + (y - b) * v) / (u * u + v * v);
                let t = t.clamp(0.0, 1.0);
                (x - a - u * t).hypot(y - b - v * t)
            }
        }
    }
}

/// Try the outward direction first, then rotate around the point to avoid ink.
fn label_position((x, y): Point, radius: f64, obstacles: &[Obstacle]) -> Point {
    let angle = (y - 320.0).atan2(x - 450.0);
    let mut best = (x, y);
    let mut score = f64::NEG_INFINITY;
    for gap in [15.0, 36.0, 58.0] {
        for i in 0..16 {
            let step = if i % 2 == 0 { i / 2 } else { -(i + 1) / 2 };
            let (sin, cos) = (angle + f64::from(step) * std::f64::consts::FRAC_PI_8).sin_cos();
            let px = x + cos * (radius + gap);
            let py = y + sin * (radius + gap);
            let margin = px.min(900.0 - px).min(py).min(640.0 - py);
            let clearance = obstacles
                .iter()
                .fold(margin, |d, item| d.min(item.clearance((px, py))));
            if clearance >= radius + 4.0 {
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

pub fn render(scene: &Scene) -> Result<Picture, String> {
    let frame = scene.frame();
    frame.validate()?;
    let project = |p| frame.project(p);
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="900" height="640" viewBox="0 0 900 640"><rect width="900" height="640" fill="white"/>"#,
    );
    let mut obstacles = Vec::new();
    for d in &scene.decls {
        let name = &d.name;
        let Some(Shape::Circle(circle)) = scene.shape(name) else {
            continue;
        };
        let (x, y) = project(circle.center);
        let r = circle.radius * frame.scale;
        if !x.is_finite() || !y.is_finite() || !r.is_finite() {
            return Err(format!("无法投影圆 {name}，请重新取景"));
        }
        let color = &scene.doc.objects[name].color;
        svg.push_str(&format!(
            r#"<circle cx="{x:.4}" cy="{y:.4}" r="{r:.4}" fill="none" stroke="{color}" stroke-width="2.8"/>"#
        ));
        obstacles.push(Obstacle::Ring((x, y), r));
    }
    for d in &scene.decls {
        let name = &d.name;
        if let Some(Shape::Segment(points)) = scene.shape(name) {
            let [a, b] = points.map(project);
            let color = &scene.doc.objects[name].color;
            svg.push_str(&format!(r#"<line x1="{:.4}" y1="{:.4}" x2="{:.4}" y2="{:.4}" stroke="{color}" stroke-width="2.5"/>"#,a.0,a.1,b.0,b.1));
            if a != b {
                obstacles.push(Obstacle::Edge(a, b));
            }
        }
        let Some(Shape::Triangle(corners)) = scene.shape(name) else {
            continue;
        };
        let [a, b, c] = corners.map(project);
        let color = &scene.doc.objects[name].color;
        svg.push_str(&format!(
            r#"<polygon points="{:.4},{:.4} {:.4},{:.4} {:.4},{:.4}" fill="none" stroke="{color}" stroke-linejoin="round" stroke-width="3.2"/>"#,
            a.0, a.1, b.0, b.1, c.0, c.1
        ));
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if p != q {
                obstacles.push(Obstacle::Edge(p, q));
            }
        }
    }
    let mut points = Vec::new();
    for d in &scene.decls {
        let name = &d.name;
        let Some(Shape::Point((x, y))) = scene.shape(name) else {
            continue;
        };
        let (px, py) = project((x, y));
        if !px.is_finite() || !py.is_finite() {
            return Err(format!("无法投影点 {name}，请重新取景"));
        }
        let color = &scene.doc.objects[name].color;
        svg.push_str(&format!(
            r#"<circle cx="{px:.4}" cy="{py:.4}" r="7.5" fill="{color}" stroke="white" stroke-width="2.4"/>"#
        ));
        obstacles.push(Obstacle::Dot((px, py), 8.0));
        points.push(Handle {
            name: name.into(),
            free: matches!(d.kind, crate::Kind::Point(..)),
            x,
            y,
            px,
            py,
        });
    }
    for p in &points {
        let item = &scene.doc.objects[&p.name];
        let formula = render_engine_svg(
            &p.name.replace('_', r"\_"),
            &EngineSvgOptions {
                font_size_px: 32.0,
                color: item.color.clone(),
                id_prefix: Some(format!("point-{}-", item.id)),
                ..Default::default()
            },
        )?;
        let width = formula.left + formula.right;
        let height = formula.ascent + formula.descent;
        let radius = width.hypot(height) / 2.0;
        let center = label_position((p.px, p.py), radius, &obstacles);
        obstacles.push(Obstacle::Dot(center, radius));
        let x = center.0 - width / 2.0 + formula.left;
        let y = center.1 - height / 2.0 + formula.ascent;
        svg.push_str(&format!(
            r#"<g transform="translate({x:.4} {y:.4})">{}</g>"#,
            formula.body
        ));
    }
    svg.push_str("</svg>");
    Ok(Picture {
        svg,
        warnings: scene.geometry.warnings(),
        frame,
        points,
    })
}
