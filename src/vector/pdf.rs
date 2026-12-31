//! PDF 1.4, single page. An isolated form applies an object's opacity once,
//! including where its fill overlaps its stroke or its arrowheads.
use super::{draw, msg, BezPath, Color, Node, PathEl, Stroke};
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
    // Convert CSS pixels to points and flip the vertical axis at the top of the page.
    let mut content = String::from("0.75 0 0 -0.75 0 480 cm\n1 j\n1 g 0 0 900 640 re f\n");
    let mut forms = Vec::new();
    let mut resources = String::new();
    let mut states = String::new();
    for node in nodes {
        let alpha = node.2.opacity.unwrap_or(1.);
        if alpha == 0. {
            continue;
        }
        if alpha == 1. {
            draw(node, |p, f, s| paint(&mut content, p, f, s))?;
        } else {
            let mut group = String::new();
            draw(node, |p, f, s| paint(&mut group, p, f, s))?;
            let i = forms.len();
            forms.push(stream("/Type /XObject /Subtype /Form /BBox [0 0 900 640] /Resources << >> /Group << /S /Transparency /I true /CS /DeviceRGB >> ", &group));
            write!(resources, "/F{i} {} 0 R ", i + 5).expect("write to string");
            write!(states, "/A{i} << /CA {alpha:.6} /ca {alpha:.6} >> ").expect("write to string");
            writeln!(content, "q /A{i} gs /F{i} Do Q").expect("write to string");
        }
    }
    let objects = [
        String::from("<< /Type /Catalog /Pages 2 0 R >>"),
        String::from("<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 675 480] /Resources << /XObject << {resources}>> /ExtGState << {states}>> >> /Contents 4 0 R >>"),
        stream("", &content),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut xref = String::from("0000000000 65535 f \n");
    let count = 1 + objects.len() + forms.len();
    for (i, object) in objects.into_iter().chain(forms).enumerate() {
        writeln!(xref, "{:010} 00000 n ", out.len()).expect("write to string");
        writeln!(out, "{} 0 obj\n{object}\nendobj", i + 1).expect("write to string");
    }
    let start = out.len();
    writeln!(out, "xref\n0 {count}\n{xref}trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF").expect("write to string");
    Ok(out.into_bytes())
}
