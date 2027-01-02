//! Page-space geometry shared by PDF and EMF. Only the positioned outlines cross
//! this boundary. No reader has to resolve a font or reconstruct a text run.
mod emf;
mod pdf;
#[cfg(test)]
mod tests;

pub(crate) use emf::{write as emf, write_in as emf_in};
pub(crate) use pdf::{write as pdf, write_in as pdf_in, write_page as pdf_page};

use crate::{labels, messages as msg, paint::Paint, Point, Style};
use kurbo::{Affine, BezPath, Circle, PathEl, QuadBez, Shape};
use svgtypes::Color;
use typeset::view::PathCommand as Cmd;

type Node<'a> = (&'a Paint, Point, &'a Style);

struct Stroke {
    color: Color,
    width: f64,
    dash: Vec<f64>,
}

/// Translate first, then scale into a finite output page. In particular, avoid
/// requiring a PDF or GDI reader to subtract two very large coordinates when
/// the user publishes a small region far from the original paper.
fn page_path(
    path: &BezPath,
    mut stroke: Option<Stroke>,
    sheet: crate::publication::Sheet,
) -> (BezPath, Option<Stroke>) {
    let mut path = path.clone();
    let [l, t, _, _] = sheet.bounds;
    path.apply_affine(Affine::translate((-l, -t)));
    path.apply_affine(Affine::scale(sheet.scale));
    if let Some(pen) = &mut stroke {
        pen.width *= sheet.scale;
        for d in &mut pen.dash {
            *d *= sheet.scale;
        }
    }
    (path, stroke)
}

fn line(points: &[Point], close: bool) -> BezPath {
    let mut path = BezPath::with_capacity(points.len() + usize::from(close));
    path.move_to(points[0]);
    for &p in &points[1..] {
        path.line_to(p);
    }
    if close {
        path.close_path();
    }
    path
}

fn outline(commands: &[Cmd], transform: Affine) -> BezPath {
    let mut path = BezPath::with_capacity(commands.len());
    for &command in commands {
        match command {
            Cmd::Move(a, b) => path.move_to((a, b)),
            Cmd::Line(a, b) => path.line_to((a, b)),
            Cmd::Quad(a, b, c, d) => {
                let start = path
                    .current_position()
                    .expect("quadratic has a start point");
                let cubic = QuadBez::new(start, (a, b).into(), (c, d).into()).raise();
                path.curve_to(cubic.p1, cubic.p2, cubic.p3);
            }
            Cmd::Cubic(a, b, c, d, e, f) => path.curve_to((a, b), (c, d), (e, f)),
            Cmd::Close => path.close_path(),
        }
    }
    path.apply_affine(transform);
    path
}

fn draw(
    (paint, offset, style): Node<'_>,
    mut emit: impl FnMut(&BezPath, Option<Color>, Option<Stroke>) -> Result<(), String>,
) -> Result<(), String> {
    let stroke = |color: Color| {
        let width = paint.width();
        Some(Stroke {
            color,
            width,
            dash: style.dash.map(|d| d.pattern(width)).unwrap_or_default(),
        })
    };
    let fill = |ink: &str| {
        (ink != "none")
            .then(|| labels::opaque_color(ink))
            .transpose()
    };
    match paint {
        Paint::Label(label) => {
            let origin = Affine::translate(offset) * Affine::rotate(label.rotation.to_radians());
            for (layout, x, y) in &label.parts {
                for piece in &layout.pieces {
                    let color =
                        labels::opaque_color(piece.color.as_deref().unwrap_or(&label.color))?;
                    for p in &piece.paths {
                        let transform = origin
                            * Affine::translate((x + p.origin.0, y + p.origin.1))
                            * Affine::scale_non_uniform(p.scale.0, p.scale.1);
                        emit(&outline(&p.d, transform), Some(color), None)?;
                    }
                }
            }
        }
        Paint::Circle {
            circle: [x, y, radius],
            stroke: ink,
            fill: inside,
            ..
        } => {
            // Bound the subdivision cost before converting a very large circumcircle.
            if *radius > i32::MAX as f64 {
                return Err(msg::vector_dimensions().into());
            }
            let circle = Circle::new((*x, *y), *radius).to_path(0.001);
            emit(&circle, fill(inside)?, stroke(labels::opaque_color(ink)?))?;
        }
        Paint::Triangle {
            triangle: [a, b, c, d, e, f],
            stroke: ink,
            fill: inside,
            ..
        } => {
            let path = line(&[(*a, *b), (*c, *d), (*e, *f)], true);
            emit(&path, fill(inside)?, stroke(labels::opaque_color(ink)?))?;
        }
        Paint::Path {
            path,
            stroke: ink,
            fill: inside,
            ..
        } => {
            let mut bez = BezPath::with_capacity(path.len());
            for &element in path {
                match element {
                    PathEl::QuadTo(a, b) => {
                        let q =
                            QuadBez::new(bez.current_position().expect("path start"), a, b).raise();
                        bez.curve_to(q.p1, q.p2, q.p3);
                    }
                    other => bez.push(other),
                }
            }
            emit(&bez, fill(inside)?, stroke(labels::opaque_color(ink)?))?;
        }
        Paint::Mark {
            strokes,
            stroke: ink,
            ..
        } => {
            let color = labels::opaque_color(ink)?;
            for points in strokes {
                emit(&line(points, false), None, stroke(color))?;
            }
        }
        Paint::Segment {
            line: [a, b, c, d],
            stroke: ink,
            ..
        }
        | Paint::Arrow {
            arrow: [a, b, c, d, ..],
            stroke: ink,
            ..
        } => {
            let color = labels::opaque_color(ink)?;
            let (start, tip) = ((*a, *b), (*c, *d));
            emit(&line(&[start, tip], false), None, stroke(color))?;
            if let Paint::Arrow {
                arrow: [_, _, _, _, e, f, g, h],
                open,
                tail,
                width,
                ..
            } = paint
            {
                let (left, right) = ((*e, *f), (*g, *h));
                if *open {
                    let solid = Stroke {
                        color,
                        width: *width,
                        dash: vec![],
                    };
                    emit(&line(&[left, tip, right], false), None, Some(solid))?;
                } else {
                    emit(&line(&[tip, left, right], true), Some(color), None)?;
                }
                if let Some([i, j, k, l]) = *tail {
                    emit(&line(&[start, (i, j), (k, l)], true), Some(color), None)?;
                }
            }
        }
    }
    Ok(())
}
