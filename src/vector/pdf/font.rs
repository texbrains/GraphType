//! Build an embedded *static* TrueType subset from the exact positioned,
//! variable-instance outlines supplied by the native shaper. A CID represents
//! one logical Unicode cluster, including a ligature or combining sequence.
//! The font program is a derivative of the bundled OFL font, not a Type 3 font
//! or a hidden text overlay. PDF text operators paint the actual subset glyphs.
use crate::{labels, messages as msg};
use kurbo::{Affine, BezPath};
use skrifa::{raw::TableProvider, FontRef, GlyphId};
use std::{collections::BTreeMap, fmt::Write};
use typeset::{
    fonts::{FaceId, Glyph as ShapedGlyph},
    view::PathCommand,
};
use write_fonts::{
    tables::{
        cmap::Cmap,
        glyf::{Bbox, GlyfLocaBuilder, Glyph, SimpleGlyph},
        head::Head,
        hhea::Hhea,
        hmtx::{Hmtx, LongMetric},
        maxp::Maxp,
        name::{Name, NameRecord},
        os2::Os2,
        post::Post,
    },
    types::{NameId, Tag, Version16Dot16},
    FontBuilder,
};

// High precision for the static outlines; keeping every coordinate inside
// ±16383 also bounds the signed deltas between successive TrueType points.
const UPEM: f64 = 8192.;
const FONT_LIMIT: f64 = 16383.;
const OFL: &str = include_str!("../../../resources/fonts/OFL.txt");
const BUNDLED: &[u8] = include_bytes!("../../../resources/fonts/NotoSansSC-VF.ttf");

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ClusterKey {
    source: String,
    width: u16,
    glyphs: Vec<(u32, i32, i32)>,
}

struct Cluster {
    key: ClusterKey,
    glyph: Glyph,
}

pub(super) struct StaticSubset {
    pub name: String,
    weight: u16,
    clusters: Vec<Cluster>,
    lookup: BTreeMap<ClusterKey, u16>,
}

fn error(reason: impl std::fmt::Display) -> String {
    msg::subset_failed("GraphType PDF", reason)
}

fn fixed(v: f64) -> Result<i32, String> {
    let v = (v * UPEM).round();
    if !v.is_finite() || v.abs() > FONT_LIMIT {
        return Err(msg::vector_dimensions().into());
    }
    Ok(v as i32)
}

fn path(g: &ShapedGlyph, x: i32, y: i32) -> Result<BezPath, String> {
    let transform = Affine::translate((f64::from(x), f64::from(y))) * Affine::scale(g.scale * UPEM);
    let mut result = BezPath::new();
    let pos = |x, y| transform * kurbo::Point::new(x, y);
    for command in g.commands.iter() {
        match *command {
            PathCommand::Move(x, y) => result.move_to(pos(x, y)),
            PathCommand::Line(x, y) => result.line_to(pos(x, y)),
            PathCommand::Quad(a, b, x, y) => result.quad_to(pos(a, b), pos(x, y)),
            // The only supported derivative font is the bundled quadratic
            // TrueType source. A future CFF face must not silently lose shape.
            PathCommand::Cubic(..) => return Err(error("Unsupported cubic outline")),
            PathCommand::Close => result.close_path(),
        }
    }
    if !result.is_finite()
        || result.elements().iter().any(|e| {
            use kurbo::PathEl::*;
            let bad = |p: kurbo::Point| p.x.abs() > FONT_LIMIT || p.y.abs() > FONT_LIMIT;
            match e {
                MoveTo(p) | LineTo(p) => bad(*p),
                QuadTo(a, b) => bad(*a) || bad(*b),
                CurveTo(a, b, c) => bad(*a) || bad(*b) || bad(*c),
                ClosePath => false,
            }
        })
    {
        return Err(msg::vector_dimensions().into());
    }
    Ok(result)
}

impl StaticSubset {
    pub fn new(face: FaceId, weight: u16, index: usize) -> Result<Self, String> {
        // Installable fsType alone does not prove that derivative font
        // construction is licensed. Restrict to the audited bundled OFL face.
        let valid = labels::fonts()
            .with_face_data(face, |bytes, index| {
                index == 0
                    && bytes == BUNDLED
                    && FontRef::from_index(bytes, index)
                        .ok()
                        .and_then(|font| font.os2().ok())
                        .is_some_and(|os2| os2.fs_type() == 0)
            })
            .unwrap_or(false);
        if !valid {
            return Err(msg::embedding_denied(
                labels::fonts().family_name(face).unwrap_or("PDF font"),
            ));
        }
        // New, non-reserved name. Six uppercase characters before '+' is the
        // PDF subset convention. The sequence is deterministic within a page.
        let mut n = index;
        let mut tag = [b'A'; 6];
        for c in tag.iter_mut().rev() {
            *c += (n % 26) as u8;
            n /= 26;
        }
        let tag = std::str::from_utf8(&tag).expect("ASCII tag");
        Ok(Self {
            name: format!("{tag}+GraphTypeText-{weight}"),
            weight,
            clusters: Vec::new(),
            lookup: BTreeMap::new(),
        })
    }

    pub fn include(
        &mut self,
        source: &str,
        glyphs: &[&ShapedGlyph],
        base: f64,
        width: f64,
    ) -> Result<u16, String> {
        // A cluster width is its actual shaped horizontal extent in em,
        // not an advance guessed from Unicode codepoint or font default.
        let width = (width.max(0.) * UPEM).round();
        if !width.is_finite() || width > f64::from(u16::MAX) {
            return Err(msg::vector_dimensions().into());
        }
        let key = ClusterKey {
            source: source.into(),
            width: width as u16,
            glyphs: glyphs
                .iter()
                .map(|g| Ok((g.id, fixed(g.x - base)?, fixed(-g.y)?)))
                .collect::<Result<_, String>>()?,
        };
        if let Some(&cid) = self.lookup.get(&key) {
            return Ok(cid);
        }
        let cid = u16::try_from(self.clusters.len() + 1).map_err(error)?;
        if cid == u16::MAX {
            return Err(error("Too many distinct text clusters"));
        }
        let mut outline = BezPath::new();
        for (g, &(_, x, y)) in glyphs.iter().zip(&key.glyphs) {
            outline.extend(path(g, x, y)?.elements().iter().copied());
        }
        let glyph = if outline.is_empty() {
            Glyph::Empty
        } else {
            let mut glyph = SimpleGlyph::from_bezpath(&outline)
                .map_err(|e| error(format!("Invalid TrueType contour: {e:?}")))?;
            glyph.overlaps = glyphs.len() > 1;
            Glyph::Simple(glyph)
        };
        self.lookup.insert(key.clone(), cid);
        self.clusters.push(Cluster { key, glyph });
        Ok(cid)
    }

    pub fn bbox(&self) -> Bbox {
        self.clusters
            .iter()
            .filter_map(|c| c.glyph.bbox())
            .fold(Bbox::default(), Bbox::union)
    }

    pub fn width(&self, cid: u16) -> f64 {
        // Match the serialized /W precision used by the PDF text engine.
        let width = f64::from(self.clusters[usize::from(cid) - 1].key.width) * 1000. / UPEM;
        (width * 1e6).round() / 1e6
    }

    pub fn widths(&self) -> String {
        let mut result = String::from("[1 [");
        for cluster in &self.clusters {
            write!(
                result,
                "{:.6} ",
                f64::from(cluster.key.width) * 1000. / UPEM
            )
            .unwrap();
        }
        result.push_str("]]");
        result
    }

    pub fn unicode_cmap(&self) -> String {
        let mut result=String::from("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /GraphType-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
        for (i, chunk) in self.clusters.chunks(100).enumerate() {
            writeln!(result, "{} beginbfchar", chunk.len()).unwrap();
            for (j, cluster) in chunk.iter().enumerate() {
                write!(result, "<{:04X}> <", i * 100 + j + 1).unwrap();
                for unit in cluster.key.source.encode_utf16() {
                    write!(result, "{unit:04X}").unwrap();
                }
                result.push_str(">\n");
            }
            result.push_str("endbfchar\n");
        }
        result.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        result.replace("/GraphType-UCS", &format!("/{}-UCS", self.name))
    }

    pub fn compile(&self) -> Result<Vec<u8>, String> {
        let mut glyf_builder = GlyfLocaBuilder::new();
        glyf_builder.add_glyph(&Glyph::Empty).map_err(error)?; // .notdef
        let mut metrics = vec![LongMetric::new(0, 0)];
        let mut mappings = BTreeMap::new();
        let mut max_points = 0;
        let mut max_contours = 0;
        let mut max_advance = 0;
        let mut min_lsb = 0;
        let mut min_rsb = 0;
        let mut max_extent = 0;
        for (i, c) in self.clusters.iter().enumerate() {
            glyf_builder.add_glyph(&c.glyph).map_err(error)?;
            let bbox = c.glyph.bbox().unwrap_or_default();
            metrics.push(LongMetric::new(c.key.width, bbox.x_min));
            max_advance = max_advance.max(c.key.width);
            min_lsb = min_lsb.min(bbox.x_min);
            let rsb = (i32::from(c.key.width) - i32::from(bbox.x_max))
                .clamp(i16::MIN.into(), i16::MAX.into()) as i16;
            min_rsb = min_rsb.min(rsb);
            max_extent = max_extent.max(bbox.x_max);
            if let Glyph::Simple(g) = &c.glyph {
                max_points = max_points.max(g.contours.iter().map(|c| c.len()).sum::<usize>());
                max_contours = max_contours.max(g.contours.len());
            }
            // PDF uses Identity CIDToGIDMap and ToUnicode. A native cmap is
            // provided for single-character clusters; PUA for compound ones.
            let mut chars = c.key.source.chars();
            let ch = chars
                .next()
                .filter(|_| chars.next().is_none())
                .unwrap_or_else(|| char::from_u32(0xF0000 + i as u32).expect("bounded CID"));
            mappings.entry(ch).or_insert(GlyphId::new((i + 1) as u32));
        }
        let (glyf, loca, loca_format) = glyf_builder.build();
        let count = u16::try_from(metrics.len()).map_err(error)?;
        let bbox = self.bbox();
        let ascent = (UPEM * 1.16) as i16;
        let descent = -(UPEM * 0.29) as i16;
        let source = FontRef::new(BUNDLED).map_err(error)?;
        let source_head = source.head().map_err(error)?;
        let head = Head {
            font_revision: source_head.font_revision(),
            created: source_head.created(),
            modified: source_head.modified(),
            units_per_em: UPEM as u16,
            x_min: bbox.x_min,
            y_min: bbox.y_min,
            x_max: bbox.x_max,
            y_max: bbox.y_max,
            index_to_loc_format: loca_format as i16,
            ..Head::default()
        };
        let hhea = Hhea::new(
            ascent.into(),
            descent.into(),
            0.into(),
            max_advance.into(),
            min_lsb.into(),
            min_rsb.into(),
            max_extent.into(),
            1,
            0,
            0,
            count,
        );
        let maxp = Maxp {
            num_glyphs: count,
            max_points: Some(u16::try_from(max_points).map_err(error)?),
            max_contours: Some(u16::try_from(max_contours).map_err(error)?),
            max_composite_points: Some(0),
            max_composite_contours: Some(0),
            max_zones: Some(1),
            max_twilight_points: Some(0),
            max_storage: Some(0),
            max_function_defs: Some(0),
            max_instruction_defs: Some(0),
            max_stack_elements: Some(0),
            max_size_of_instructions: Some(0),
            max_component_elements: Some(0),
            max_component_depth: Some(0),
        };
        let cmap = Cmap::from_mappings(mappings.into_iter()).map_err(error)?;
        let name=Name::new([(0,"Copyright 2014-2021 Adobe; derived from the bundled Noto Sans SC under SIL OFL 1.1".into()),(1,"GraphType Text".into()),(2,format!("Weight {}",self.weight)),(3,self.name.clone()),(4,self.name.clone()),(5,"Version 1.0".into()),(6,self.name.clone()),(13,OFL.into()),(14,"https://scripts.sil.org/OFL".into())].into_iter().map(|(id,s)|NameRecord::new(3,1,0x409,NameId::new(id),s.into())).collect());
        let os2 = Os2 {
            us_weight_class: self.weight,
            us_width_class: 5,
            fs_type: 0,
            ach_vend_id: Tag::new(b"GTyp"),
            s_typo_ascender: ascent,
            s_typo_descender: descent,
            us_win_ascent: u16::try_from(ascent.max(bbox.y_max)).map_err(error)?,
            us_win_descent: descent.min(bbox.y_min).unsigned_abs(),
            us_first_char_index: 0,
            us_last_char_index: 0xffff,
            ..Os2::default()
        };
        let post = Post {
            version: Version16Dot16::VERSION_3_0,
            ..Post::default()
        };
        let mut builder = FontBuilder::new();
        builder
            .add_table(&head)
            .map_err(error)?
            .add_table(&hhea)
            .map_err(error)?
            .add_table(&maxp)
            .map_err(error)?
            .add_table(&Hmtx::new(metrics, vec![]))
            .map_err(error)?
            .add_table(&glyf)
            .map_err(error)?
            .add_table(&loca)
            .map_err(error)?
            .add_table(&cmap)
            .map_err(error)?
            .add_table(&name)
            .map_err(error)?
            .add_table(&os2)
            .map_err(error)?
            .add_table(&post)
            .map_err(error)?;
        Ok(builder.build())
    }
}
