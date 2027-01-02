//! Native PDF text painting. The visible glyphs carry their Unicode cluster
//! mapping in a real embedded CIDFontType2, with the original shaped position,
//! rotation, color and page scale. Mapped math glyphs share the native PDF
//! resource dictionary with the cubic CFF subsets.
use super::{font::StaticSubset, rgb, stream};
use crate::{labels::Text, messages as msg, publication::Sheet};
use kurbo::{Affine, Shape};
use std::{collections::BTreeMap, fmt::Write};
use svgtypes::Color;
use typeset::fonts::{FaceId, Glyph};

#[derive(Default)]
pub(super) struct Fonts {
    faces: BTreeMap<(FaceId, u16), usize>,
    subsets: Vec<StaticSubset>,
    pub math: super::math::MathFonts,
}

impl Fonts {
    fn font(&mut self, face: FaceId, weight: u16) -> Result<usize, String> {
        if let Some(&i) = self.faces.get(&(face, weight)) {
            return Ok(i);
        }
        let i = self.subsets.len();
        self.subsets.push(StaticSubset::new(face, weight, i)?);
        self.faces.insert((face, weight), i);
        Ok(i)
    }

    pub fn write(
        &mut self,
        out: &mut String,
        text: &Text,
        origin: Affine,
        sheet: Sheet,
        color: Color,
    ) -> Result<(), String> {
        if !text.size.is_finite() || text.size <= 0. {
            return Err(msg::vector_dimensions().into());
        }
        let size = text.size * sheet.scale;
        if !size.is_finite() || size <= 0. {
            return Err(msg::vector_dimensions().into());
        }
        let mut clusters: BTreeMap<usize, Vec<&Glyph>> = BTreeMap::new();
        for g in &text.run.glyphs {
            clusters.entry(g.cluster).or_default().push(g);
        }
        let clusters: Vec<_> = clusters.into_iter().collect();
        // Logical cluster order comes from byte offsets; visual x positions
        // determine advances, including kerning and ligature shaping.
        let starts: Vec<_> = clusters
            .iter()
            .map(|(_, g)| g.iter().map(|g| g.x).fold(f64::INFINITY, f64::min))
            .collect();
        let mut sorted = starts.clone();
        sorted.sort_by(f64::total_cmp);
        sorted.dedup();
        let transform = origin * Affine::translate(text.origin);
        let [a, b, c, d, _, _] = transform.as_coeffs();
        // Keep adjacent logical clusters in a single PDF text object. TJ
        // adjusts the quantized TrueType advance to the exact shaped origin,
        // preserving kerning and helping extraction of rotated or mixed runs.
        #[derive(Default)]
        struct Run {
            font: usize,
            x: f64,
            y: f64,
            base: f64,
            width: f64,
            commands: String,
        }
        let flush = |out: &mut String, run: &mut Run| {
            if run.commands.is_empty() {
                return;
            }
            rgb(out, color, "rg");
            let font = run.font;
            writeln!(
                out,
                "BT /T{font} {size:.8} Tf {a:.10} {b:.10} {:.10} {:.10} {:.8} {:.8} Tm [{}] TJ ET",
                -c, -d, run.x, run.y, run.commands
            )
            .unwrap();
            run.commands.clear();
        };
        let mut run = Run::default();
        for (i, (start, glyphs)) in clusters.iter().enumerate() {
            let end = clusters
                .get(i + 1)
                .map_or(text.source.len(), |(next, _)| *next);
            let source = text
                .source
                .get(*start..end)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| msg::font_unavailable().to_owned())?;
            let base = starts[i];
            let advance = sorted.partition_point(|&x| x <= base);
            let width = sorted
                .get(advance)
                .copied()
                .unwrap_or(text.run.metrics.width)
                - base;
            let pos = transform * kurbo::Point::new(base * text.size, 0.);
            let (x, y) = sheet.project((pos.x, pos.y));
            if ![a, b, c, d, x, y, base, width]
                .iter()
                .all(|v| v.is_finite())
            {
                return Err(msg::vector_dimensions().into());
            }
            // Entirely out-of-region clusters must not leave searchable text
            // outside the crop. For a partially visible glyph, retain the
            // whole Unicode cluster; page clipping still controls paint.
            let mut visible = false;
            for g in glyphs {
                if g.commands.is_empty() {
                    continue;
                }
                let tr = transform
                    * Affine::translate((g.x * text.size, g.y * text.size))
                    * Affine::scale_non_uniform(g.scale * text.size, -g.scale * text.size);
                let p = crate::vector::outline(&g.commands, tr);
                if !p.is_finite() {
                    return Err(msg::vector_dimensions().into());
                }
                let r = p.bounding_box();
                let [l, t, right, bottom] = sheet.bounds;
                visible |= r.x1 >= l && r.x0 <= right && r.y1 >= t && r.y0 <= bottom;
            }
            if glyphs.iter().all(|g| g.commands.is_empty()) {
                // Spaces have no ink, but their shaped advance is real text.
                let end = transform * kurbo::Point::new((base + width) * text.size, 0.);
                let [l, t, r, b] = sheet.bounds;
                visible = pos.x.max(end.x) >= l
                    && pos.x.min(end.x) <= r
                    && pos.y.max(end.y) >= t
                    && pos.y.min(end.y) <= b;
            }
            if !visible {
                flush(out, &mut run);
                continue;
            }
            let first = glyphs[0];
            if glyphs
                .iter()
                .any(|g| g.face != first.face || g.weight != first.weight)
            {
                return Err(msg::font_unavailable().into());
            }
            let font = self.font(first.face, first.weight)?;
            let cid = self.subsets[font].include(source, glyphs, base, width)?;
            if run.commands.is_empty() || run.font != font {
                flush(out, &mut run);
                run.font = font;
                run.x = x;
                run.y = y;
            } else {
                // TJ units are thousandths of a text-space em; subtraction
                // of this amount reaches the next exact shaped baseline.
                let correction = run.width - (base - run.base) * 1000.;
                write!(run.commands, "{correction:.8} ").unwrap();
            }
            write!(run.commands, "<{cid:04X}> ").unwrap();
            run.base = base;
            run.width = self.subsets[font].width(cid);
        }
        flush(out, &mut run);
        Ok(())
    }

    pub fn objects(&self, start: usize) -> Result<(String, Vec<String>), String> {
        let mut resources = String::new();
        let mut objects = Vec::new();
        for (i, font) in self.subsets.iter().enumerate() {
            let id = start + objects.len();
            let name = &font.name;
            // Type0 composite font; each CID is the glyph ID in its embedded
            // fully static TrueType subset. No platform font substitution.
            objects.push(format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",id+1,id+4));
            objects.push(format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /CIDToGIDMap /Identity /DW 1000 /W {} >>",id+2,font.widths()));
            let b = font.bbox();
            let [l, t, r, b] =
                [b.x_min, b.y_min, b.x_max, b.y_max].map(|v| f64::from(v) * 1000. / 8192.);
            objects.push(format!("<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [{l:.4} {t:.4} {r:.4} {b:.4}] /ItalicAngle 0 /Ascent 1160 /Descent -290 /CapHeight 750 /StemV 80 /FontFile2 {} 0 R >>",id+3));
            let font_bytes = font.compile()?;
            // ASCIIHex keeps the writer's object offset bookkeeping simple;
            // the unfiltered bytes are a complete static sfnt FontFile2.
            let mut data = String::with_capacity(font_bytes.len() * 2 + 2);
            for &byte in &font_bytes {
                write!(data, "{byte:02X}").unwrap();
            }
            data.push_str(">\n");
            objects.push(stream(
                &format!("/Length1 {} /Filter /ASCIIHexDecode ", font_bytes.len()),
                &data,
            ));
            objects.push(stream("", &font.unicode_cmap()));
            write!(resources, "/T{i} {id} 0 R ").unwrap();
        }
        let (math_resources, math_objects) = self.math.objects(start + objects.len())?;
        resources.push_str(&math_resources);
        objects.extend(math_objects);
        if !resources.is_empty() {
            resources = format!("/Font << {resources}>> ");
        }
        Ok((resources, objects))
    }
}
