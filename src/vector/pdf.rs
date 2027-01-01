//! PDF 1.4, single page. An isolated form applies an object's opacity once,
//! including where its fill overlaps its stroke or its arrowheads.
mod font;
mod text;
use super::{draw, msg, page_path, BezPath, Color, Node, PathEl, Stroke};
use crate::publication::Sheet;
use crate::{labels, paint::Paint};
use kurbo::Affine;
use std::fmt::Write;

fn rgb(out: &mut String, color: Color, op: &str) {
    let [r, g, b] = [color.red, color.green, color.blue].map(|v| f64::from(v) / 255.);
    writeln!(out, "{r:.5} {g:.5} {b:.5} {op}").expect("write to string");
}

fn paint(
    out: &mut String,
    path: &BezPath,
    fill: Option<Color>,
    stroke: Option<Stroke>,
) -> Result<(), String> {
    if !path.is_finite() {
        return Err(msg::vector_dimensions().into());
    }
    if let Some(color) = fill {
        rgb(out, color, "rg");
    }
    if let Some(pen) = &stroke {
        rgb(out, pen.color, "RG");
        write!(out, "{:.4} w [", pen.width).expect("write to string");
        for v in &pen.dash {
            write!(out, "{v:.4} ").expect("write to string");
        }
        out.push_str("] 0 d\n");
    }
    for el in path {
        match el {
            PathEl::MoveTo(p) => writeln!(out, "{:.4} {:.4} m", p.x, p.y),
            PathEl::LineTo(p) => writeln!(out, "{:.4} {:.4} l", p.x, p.y),
            PathEl::CurveTo(a, b, c) => writeln!(
                out,
                "{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} c",
                a.x, a.y, b.x, b.y, c.x, c.y
            ),
            PathEl::ClosePath => writeln!(out, "h"),
            PathEl::QuadTo(..) => unreachable!("quadratics already raised to cubics"),
        }
        .expect("write to string");
    }
    out.push_str(match (fill, stroke) {
        (Some(_), Some(_)) => "B\n",
        (Some(_), None) => "f\n",
        _ => "S\n",
    });
    Ok(())
}

fn stream(dict: &str, body: &str) -> String {
    format!(
        "<< {dict}/Length {} >>\nstream\n{body}endstream",
        body.len()
    )
}

pub(crate) fn write<'a>(nodes: impl Iterator<Item = Node<'a>>) -> Result<Vec<u8>, String> {
    write_in(nodes, Sheet::default())
}

pub(crate) fn write_in<'a>(
    nodes: impl Iterator<Item = Node<'a>>,
    sheet: Sheet,
) -> Result<Vec<u8>, String> {
    // Translate the geometry in Rust, then convert CSS pixels to points and
    // flip y in PDF. Page-local coordinates retain precision far off paper.
    let (w, h) = (sheet.width, sheet.height);
    let (width, height) = (w * 0.75, h * 0.75);
    let mut content = format!("0.75 0 0 -0.75 0 {height} cm\n1 j\n1 g 0 0 {w} {h} re f\n");
    let write_node = |out: &mut String, node: Node<'_>, fonts: &mut text::Fonts| {
        // Native text is real visible text, never a duplicate outline or
        // hidden OCR layer. Mathematical shapes keep the exact path writer.
        if let Paint::Label(label) = node.0 {
            let origin = Affine::translate(node.1) * Affine::rotate(label.rotation.to_radians());
            for (layout, x, y) in &label.parts {
                let layout_origin = origin * Affine::translate((*x, *y));
                for piece in &layout.pieces {
                    let color =
                        labels::opaque_color(piece.color.as_deref().unwrap_or(&label.color))?;
                    if let Some(text) = &piece.text {
                        fonts.write(out, text, layout_origin, sheet, color)?;
                    } else {
                        for p in &piece.paths {
                            let transform = layout_origin
                                * Affine::translate(p.origin)
                                * Affine::scale_non_uniform(p.scale.0, p.scale.1);
                            let path = super::outline(&p.d, transform);
                            let (path, stroke) = page_path(&path, None, sheet);
                            paint(out, &path, Some(color), stroke)?;
                        }
                    }
                }
            }
            Ok(())
        } else {
            draw(node, |path, fill, stroke| {
                let (path, stroke) = page_path(path, stroke, sheet);
                paint(out, &path, fill, stroke)
            })
        }
    };
    let mut fonts = text::Fonts::default();
    let mut forms = Vec::new();
    let mut resources = String::new();
    let mut states = String::new();
    for node in nodes {
        let alpha = node.2.opacity.unwrap_or(1.);
        if alpha == 0. {
            continue;
        }
        let (fill, stroke) = node.0.component_alpha(node.2);
        let component = fill != 1. || stroke != 1.;
        if alpha == 1. && !component {
            write_node(&mut content, node, &mut fonts)?;
        } else {
            let mut group = String::new();
            let mut group_resources = String::new();
            if component {
                group.push_str("/C gs\n");
                write!(
                    group_resources,
                    "/ExtGState << /C << /ca {fill:.6} /CA {stroke:.6} >> >> "
                )
                .unwrap();
            }
            write_node(&mut group, node, &mut fonts)?;
            let i = forms.len();
            forms.push((group_resources, group));
            write!(resources, "/F{i} {} 0 R ", i + 5).expect("write to string");
            write!(states, "/A{i} << /CA {alpha:.6} /ca {alpha:.6} >> ").expect("write to string");
            writeln!(content, "q /A{i} gs /F{i} Do Q").expect("write to string");
        }
    }
    let (font_resources, font_objects) = fonts.objects(5 + forms.len())?;
    let forms=forms.into_iter().map(|(group_resources,group)|stream(&format!("/Type /XObject /Subtype /Form /BBox [0 0 {w} {h}] /Resources << {group_resources}{font_resources}>> /Group << /S /Transparency /I true /CS /DeviceRGB >> "),&group));
    let objects = [
        String::from("<< /Type /Catalog /Pages 2 0 R >>"),
        String::from("<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Resources << /XObject << {resources}>> /ExtGState << {states}>> {font_resources}>> /Contents 4 0 R >>"),
        stream("", &content),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut xref = String::from("0000000000 65535 f \n");
    let count = 1 + objects.len() + forms.len() + font_objects.len();
    for (i, object) in objects
        .into_iter()
        .chain(forms)
        .chain(font_objects)
        .enumerate()
    {
        writeln!(xref, "{:010} 00000 n ", out.len()).expect("write to string");
        writeln!(out, "{} 0 obj\n{object}\nendobj", i + 1).expect("write to string");
    }
    let start = out.len();
    writeln!(out, "xref\n0 {count}\n{xref}trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF").expect("write to string");
    Ok(out.into_bytes())
}
