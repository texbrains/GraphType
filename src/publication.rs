//! Publication uses the same paper positions and selected glyphs as the canvas.
use crate::{
    labels::{fonts, Glyph, Label, Path, Text},
    messages as msg,
    paint::Paint,
    subset::Usage,
    Point,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write,
};
use typeset::{fonts::FaceId, view::PathCommand as Cmd};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Svg,
    Text,
    Embedded,
    Tikz,
}

impl Format {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "svg" => Ok(Self::Svg),
            "svg-text" => Ok(Self::Text),
            "svg-embedded" => Ok(Self::Embedded),
            "tikz" => Ok(Self::Tikz),
            _ => Err(msg::unknown_format().into()),
        }
    }
}

/// A finite publication region in the editor's canonical projected coordinates.
/// Its physical size is independent of the workspace, with uniform scaling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sheet {
    pub bounds: [f64; 4],
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            bounds: [0., 0., 900., 640.],
            width: 900.,
            height: 640.,
            scale: 1.,
        }
    }
}

impl Sheet {
    pub(crate) fn new(bounds: [f64; 4], width: Option<f64>) -> Result<Self, String> {
        let [l, t, r, b] = bounds;
        let span = r - l;
        let rise = b - t;
        let width = width.unwrap_or(span);
        let scale = width / span;
        let height = rise * scale;
        // Keep the finite output size valid in all coordinate backends, and
        // reject degenerate regions before they reach any vector writer.
        if !bounds.iter().all(|v| v.is_finite())
            || !span.is_finite()
            || !rise.is_finite()
            || span <= 0.
            || rise <= 0.
            || !(0.25..=1_000_000.).contains(&width)
            || !(0.25..=1_000_000.).contains(&height)
            || !scale.is_finite()
            || scale <= 0.
        {
            return Err(msg::export_region().into());
        }
        Ok(Self {
            bounds,
            width,
            height,
            scale,
        })
    }

    pub(crate) fn project(self, (x, y): Point) -> Point {
        (
            (x - self.bounds[0]) * self.scale,
            (y - self.bounds[1]) * self.scale,
        )
    }
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn data(d: &[Cmd]) -> String {
    let mut out = String::new();
    for cmd in d {
        match *cmd {
            Cmd::Move(a, b) => write!(out, "M{a} {b}"),
            Cmd::Line(a, b) => write!(out, "L{a} {b}"),
            Cmd::Quad(a, b, c, d) => write!(out, "Q{a} {b} {c} {d}"),
            Cmd::Cubic(a, b, c, d, e, f) => write!(out, "C{a} {b} {c} {d} {e} {f}"),
            Cmd::Close => out.write_char('Z'),
        }
        .expect("write to string");
    }
    out
}

#[derive(Default)]
struct Page {
    defs: String,
    body: String,
    glyphs: HashMap<Glyph, usize>,
    faces: BTreeMap<FaceId, (String, Usage)>,
}

impl Page {
    fn path(&mut self, p: &Path, fill: &str) {
        let (x, y) = p.origin;
        let (a, b) = p.scale;
        let transform = format!("translate({x} {y}) scale({a} {b})");
        if let Some(glyph) = p.glyph {
            let next = self.glyphs.len();
            let id = self.glyphs.entry(glyph).or_insert_with(|| {
                write!(self.defs, r#"<path id="g{next}" d="{}"/>"#, data(&p.d))
                    .expect("write to string");
                next
            });
            write!(
                self.body,
                r##"<use xlink:href="#g{id}" fill="{fill}" transform="{transform}"/>"##
            )
            .expect("write to string");
        } else {
            write!(
                self.body,
                r#"<path d="{}" fill="{fill}" transform="{transform}"/>"#,
                data(&p.d)
            )
            .expect("write to string");
        }
    }

    fn embed_fonts(&mut self) -> Result<(), String> {
        for (&face, (alias, usage)) in &self.faces {
            let family = fonts()
                .family_name(face)
                .ok_or_else(msg::font_unavailable)?;
            let subset = fonts()
                .with_face_data(face, |bytes, index| usage.subset(bytes, index, family))
                .ok_or_else(msg::font_unavailable)??;
            write!(self.defs, "<style>@font-face{{font-family:'{alias}';")
                .expect("write to string");
            if let Some((min, max)) = subset.weights {
                write!(self.defs, "font-weight:{min} {max};").expect("write to string");
            }
            write!(self.defs, "src:url(data:font/{};base64,", subset.extension)
                .expect("write to string");
            STANDARD.encode_string(&subset.bytes, &mut self.defs);
            self.defs.push_str(")}</style>");
        }
        Ok(())
    }

    fn text(&mut self, text: &Text, fill: &str, format: Format) -> Result<(), String> {
        let (x, y) = text.origin;
        let size = text.size;
        // Cluster indices can descend for RTL text. Serialize the logical text once
        // per contiguous face and keep each run's measured horizontal origin.
        let mut glyphs: Vec<_> = text.run.glyphs.iter().collect();
        glyphs.sort_by_key(|g| g.cluster);
        let mut i = 0;
        while i < glyphs.len() {
            let first = glyphs[i];
            let face = first.face;
            let weight = first.weight;
            let mut dx = first.x;
            let start = i;
            i += 1;
            while i < glyphs.len() && glyphs[i].face == face && glyphs[i].weight == weight {
                dx = dx.min(glyphs[i].x);
                i += 1;
            }
            let end = glyphs.get(i).map_or(text.source.len(), |g| g.cluster);
            let source = &text.source[first.cluster..end];
            let content = xml(source);
            let family = if format == Format::Embedded {
                let n = self.faces.len();
                let (alias, usage) = self
                    .faces
                    .entry(face)
                    .or_insert_with(|| (format!("GTFont{n}"), Usage::default()));
                usage.include(source, glyphs[start..i].iter().map(|g| g.id));
                alias.clone()
            } else {
                xml(fonts()
                    .family_name(face)
                    .ok_or_else(msg::font_unavailable)?)
            };
            let left = x + dx * size;
            write!(
                self.body,
                r#"<text x="{left}" y="{y}" font-size="{size}" fill="{fill}" font-family="{family}" font-weight="{weight}" xml:space="preserve">{content}</text>"#
            ).expect("write to string");
        }
        Ok(())
    }

    fn label(&mut self, label: &Label, (x, y): Point, format: Format) -> Result<(), String> {
        write!(
            self.body,
            r#"<g transform="translate({x} {y}) rotate({})">"#,
            label.rotation
        )
        .expect("write to string");
        for (layout, dx, dy) in &label.parts {
            write!(self.body, r#"<g transform="translate({dx} {dy})">"#).expect("write to string");
            for piece in &layout.pieces {
                let fill = xml(piece.color.as_deref().unwrap_or(&label.color));
                if let Some(text) = piece.text.as_ref().filter(|_| format != Format::Svg) {
                    self.text(text, &fill, format)?;
                } else {
                    for p in &piece.paths {
                        self.path(p, &fill)
                    }
                }
            }
            self.body.push_str("</g>");
        }
        self.body.push_str("</g>");
        Ok(())
    }
}

pub(crate) fn svg<'a>(
    nodes: impl Iterator<Item = (&'a Paint, Point, &'a crate::Style)>,
    format: Format,
) -> Result<String, String> {
    svg_in(nodes, format, Sheet::default())
}

pub(crate) fn svg_in<'a>(
    nodes: impl Iterator<Item = (&'a Paint, Point, &'a crate::Style)>,
    format: Format,
    sheet: Sheet,
) -> Result<String, String> {
    let mut page = Page::default();
    for (body, offset, style) in nodes {
        if let Some(o) = style.opacity {
            write!(page.body, r#"<g opacity="{o}">"#).unwrap();
        }
        let (fill, stroke) = body.component_alpha(style);
        let component = fill != 1. || stroke != 1.;
        if component {
            write!(
                page.body,
                r#"<g fill-opacity="{fill}" stroke-opacity="{stroke}">"#
            )
            .unwrap();
        }
        match body {
            Paint::Label(label) => page.label(label, offset, format)?,
            shape => shape.write_shape(&mut page.body, style),
        }
        if component {
            page.body.push_str("</g>");
        }
        if style.opacity.is_some() {
            page.body.push_str("</g>");
        }
    }
    page.embed_fonts()?;
    if sheet == Sheet::default() {
        // The fixed-paper path remains byte-for-byte compatible.
        return Ok(format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="900" height="640" viewBox="0 0 900 640"><defs>{}</defs><rect width="900" height="640" fill="white"/>{}</svg>"#,
            page.defs, page.body
        ));
    }
    let [l, t, r, b] = sheet.bounds;
    let (w, h) = (r - l, b - t);
    Ok(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{}" height="{}" viewBox="{l} {t} {w} {h}" overflow="hidden"><defs>{}</defs><rect x="{l}" y="{t}" width="{w}" height="{h}" fill="white"/>{}</svg>"#,
        sheet.width, sheet.height, page.defs, page.body
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DisplayList, Edit, Editor};
    use typeset::fonts::Fonts;

    #[test]
    fn embedded_svg_can_reshape_the_whole_page_from_one_small_subset() {
        let mut editor = Editor::default();
        let edit = Edit::Apply {
            source: r#"A=(0,0)
T=text(A,"AV office é")
C=formula(A,"\\text{时间}\\textbf{温度}")
S=text(A,"温度 $t$ 时间")"#
                .into(),
        };
        let list = editor
            .edit(vec![edit], false, |scene, _| {
                DisplayList::build(scene, None)
            })
            .unwrap();
        let svg = list.export(Format::Embedded).unwrap();
        assert_eq!(svg.matches("@font-face").count(), 1);
        assert!(svg.contains("font-weight:100 900;"));
        assert!(svg.contains(r#"font-weight="400""#));
        assert!(svg.contains(r#"font-weight="700""#));
        let (_, rest) = svg.split_once("data:font/ttf;base64,").unwrap();
        let data = STANDARD.decode(rest.split_once(')').unwrap().0).unwrap();
        assert!(data.len() < 100_000, "{} bytes", data.len());
        let mut db = fontdb::Database::new();
        db.load_font_data(data);
        let subset = Fonts::new(db);
        for (content, style) in [
            ("AV office é", ""),
            ("时间", ""),
            ("温度 ", ""),
            ("温度", "bold"),
        ] {
            let run = |f: &Fonts| f.shape("Noto Sans SC", content, style).unwrap();
            let expected = run(fonts());
            let actual = run(&subset);
            assert_eq!(actual.metrics, expected.metrics);
            assert_eq!(actual.glyphs.len(), expected.glyphs.len());
            for (a, b) in actual.glyphs.iter().zip(&expected.glyphs) {
                assert_eq!(
                    (a.x, a.y, a.scale, a.cluster),
                    (b.x, b.y, b.scale, b.cluster)
                );
                assert_eq!(a.commands, b.commands);
            }
        }
    }
}
