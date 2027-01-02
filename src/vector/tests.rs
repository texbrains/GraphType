use super::*;
use crate::Dash;

#[test]
fn quadratics_reach_the_same_endpoints_after_rotation() {
    let path = outline(
        &[Cmd::Move(0., 0.), Cmd::Quad(0., 3., 3., 3.), Cmd::Close],
        Affine::new([0., 1., -1., 0., 10., 20.]),
    );
    assert_eq!(
        path.elements(),
        &[
            PathEl::MoveTo((10., 20.).into()),
            PathEl::CurveTo((8., 20.).into(), (7., 21.).into(), (7., 23.).into()),
            PathEl::ClosePath,
        ]
    );
}

fn triangle() -> Paint {
    Paint::Triangle {
        triangle: [50., 100., 150., 200., 50., 200.],
        stroke: "#334455".into(),
        fill: "#0011cc".into(),
        width: 2.,
    }
}

#[test]
fn pdf_references_resolve_to_the_page_and_transparency_groups() {
    let shape = triangle();
    let style = Style {
        opacity: Some(0.4),
        dash: Some(Dash::Dashed),
        ..Style::default()
    };
    let bytes = pdf([(&shape, (0., 0.), &style)].into_iter()).unwrap();
    let doc = String::from_utf8(bytes).unwrap();
    assert!(doc.contains("/MediaBox [0 0 675 480]"));
    assert!(doc.contains("/S /Transparency"));
    assert!(doc.contains("/ca 0.400000"));
    assert!(doc.contains("[8.0000 4.0000 ] 0 d"));
    assert!(doc.contains("50.0000 100.0000 m"));
    let offset = doc.lines().rev().nth(1).unwrap().parse::<usize>().unwrap();
    let mut lines = doc[offset..].lines();
    assert_eq!(lines.next(), Some("xref"));
    assert_eq!(lines.next(), Some("0 6"));
    for (index, reference) in lines.skip(1).take(5).enumerate() {
        let at = reference[..10].parse::<usize>().unwrap();
        assert!(doc[at..].starts_with(&format!("{} 0 obj", index + 1)));
    }
}

#[test]
fn emf_encodes_geometry_and_rejects_unrepresentable_transparency() {
    let shape = triangle();
    let mut style = Style {
        dash: Some(Dash::Dashed),
        ..Style::default()
    };
    let bytes = emf([(&shape, (0., 0.), &style)].into_iter()).unwrap();
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    assert_eq!(word(40), 0x464D_4520);
    assert_eq!(word(48) as usize, bytes.len());
    assert_eq!((word(16), word(20)), (3599, 2559));
    // GDI+ recovers the inclusive pixel bounds from the physical frame.
    let pixels = |end: u32| (end * 384 + 1270) / 2540 + 1;
    assert_eq!((pixels(word(32)), pixels(word(36))), (3600, 2560));
    let mut records = Vec::new();
    let mut plus_records = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        let len = word(pos + 4) as usize;
        assert!(len >= 8 && len.is_multiple_of(4));
        records.push(word(pos));
        if word(pos) == 70 {
            assert_eq!(word(pos + 12), 0x2b46_4d45); // EMF+
            assert_eq!(word(pos + 8) as usize, len - 12);
            let mut at = pos + 16;
            while at < pos + len {
                let kind = word(at) & 0xffff;
                let flags = word(at) >> 16;
                let size = word(at + 4) as usize;
                assert!(size >= 12 && size.is_multiple_of(4));
                assert_eq!(word(at + 8) as usize, size - 12);
                assert!(at + size <= pos + len);
                plus_records.push(kind);
                match (kind, flags) {
                    (0x4001, 1) => {
                        assert_eq!(word(at + 12), 0xdbc0_1002);
                        assert_eq!(word(at + 20), 384);
                        assert_eq!(word(at + 24), 384);
                    }
                    (0x401e, 9) => assert_eq!(size, 12), // AA mode
                    (0x4008, 0x0300) => {
                        let count = word(at + 16) as usize;
                        assert_eq!(word(at + 20), 0x2000); // winding, float points
                        assert_eq!(size, 24 + count * 8 + count.next_multiple_of(4));
                        let kinds = at + 24 + count * 8;
                        assert_eq!(bytes[kinds], 0); // MoveTo
                        assert_eq!(bytes[kinds + count - 1] & 0x80, 0x80); // Close
                    }
                    (0x4008, 0x0201) => {
                        assert_eq!(word(at + 20), 0x188); // join, dash offset and array
                        assert_eq!(word(at + 28), 2_f32.to_bits());
                        assert_eq!(word(at + 40), 2); // dash count
                        assert_eq!(word(at + 44), 4_f32.to_bits());
                        assert_eq!(word(at + 48), 2_f32.to_bits());
                        assert_eq!(word(at + 60), 0xff33_4455);
                    }
                    (0x4014, 0x8000) => assert_eq!(size, 16),
                    (0x4015, 0) => assert_eq!(word(at + 12), 1),
                    _ => {}
                }
                at += size;
            }
            assert_eq!(at, pos + len);
        }
        if word(pos) == 95 {
            assert_eq!(word(pos + 40), 0x554433); // COLORREF
            assert_eq!(word(pos + 48), 2);
            assert_eq!(word(pos + 52), 8 * 64);
            assert_eq!(word(pos + 56), 4 * 64);
        }
        pos += len;
    }
    assert_eq!(pos, bytes.len());
    assert_eq!(records.len(), word(52) as usize);
    assert_eq!(records.last(), Some(&14));
    assert!(records.contains(&95) && records.contains(&63));
    // Neither representation uses an image or blit record. The same geometry
    // remains vector in both the antialiased and compatibility playback modes.
    assert_eq!(plus_records.first(), Some(&0x4001));
    assert_eq!(plus_records.last(), Some(&0x4002));
    assert!(
        plus_records.contains(&0x401e)
            && plus_records.contains(&0x4014)
            && plus_records.contains(&0x4015)
    );
    assert!(!records.iter().any(|n| matches!(n, 76..=81 | 114 | 116)));
    assert!(!plus_records.iter().any(|n| matches!(n, 0x401a | 0x401b)));
    style.opacity = Some(0.75);
    assert_eq!(
        emf([(&shape, (0., 0.), &style)].into_iter()).unwrap_err(),
        msg::emf_transparency()
    );
}

#[test]
fn finite_publication_region_has_the_same_crop_and_scale_in_all_writers() {
    use crate::publication::{self, Format, Sheet};
    let sheet = Sheet::new([25., 50., 225., 250.], Some(100.)).unwrap();
    let shape = triangle();
    let style = Style {
        dash: Some(Dash::Dashed),
        ..Style::default()
    };
    let nodes = || [(&shape, (0., 0.), &style)].into_iter();
    for format in [Format::Svg, Format::Text, Format::Embedded] {
        let svg = publication::svg_in(nodes(), format, sheet).unwrap();
        assert!(
            svg.contains(r#"width="100" height="100" viewBox="25 50 200 200" overflow="hidden""#)
        );
        assert!(svg.contains(r#"<rect x="25" y="50" width="200" height="200""#));
        assert!(svg.contains("50.0000,100.0000"));
    }
    let pdf = String::from_utf8(pdf_in(nodes(), sheet).unwrap()).unwrap();
    assert!(pdf.contains("/MediaBox [0 0 75 75]"));
    assert!(pdf.contains("0.75 0 0 -0.75 0 75 cm"));
    assert!(pdf.contains("0 0 100 100 re f"));
    assert!(pdf.contains("12.5000 25.0000 m"));
    let tikz = crate::tikz::write_in(nodes(), sheet, crate::MathFont::default()).unwrap();
    assert!(tikz.contains(r"\clip (0,0) rectangle (100,100);"));
    assert!(tikz.contains(r"line width=0.75bp"));
    assert!(tikz.contains("(12.5,25) -- (62.5,75) -- (12.5,75) -- cycle;"));
    let bytes = emf_in(nodes(), sheet).unwrap();
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    assert_eq!((word(16), word(20)), (399, 399));
    let mut at = 0;
    let mut move_to = false;
    let mut modern_path = false;
    while at < bytes.len() {
        let len = word(at + 4) as usize;
        if word(at) == 27 && word(at + 8) == 800 && word(at + 12) == 1600 {
            // GDI: (50-25, 100-50) * 0.5 * 64 logical units.
            move_to = true;
        }
        if word(at) == 70
            && word(at + 16) == 0x0300_4008
            && word(at + 40) == 12.5_f32.to_bits()
            && word(at + 44) == 25_f32.to_bits()
        {
            modern_path = true;
        }
        at += len;
    }
    assert!(move_to && modern_path);
    let alpha = Style {
        opacity: Some(0.4),
        ..Style::default()
    };
    let pdf = String::from_utf8(pdf_in([(&shape, (0., 0.), &alpha)].into_iter(), sheet).unwrap())
        .unwrap();
    assert!(pdf.contains("/BBox [0 0 100 100]"));
}

#[test]
fn publication_region_rejects_invalid_or_excessive_sizes() {
    use crate::publication::Sheet;
    for (bounds, width) in [
        ([0., 0., 0., 10.], None),
        ([0., 10., 10., 0.], None),
        ([0., 0., 10., f64::INFINITY], None),
        ([0., 0., 10., 10.], Some(f64::NAN)),
        ([0., 0., 10., 10.], Some(-1.)),
        ([0., 0., 10., 10.], Some(1_000_001.)),
    ] {
        assert!(Sheet::new(bounds, width).is_err());
    }
    let crop = Sheet::new([-100., -25., 20., 35.], None).unwrap();
    assert_eq!((crop.width, crop.height, crop.scale), (120., 60., 1.));
    assert_eq!(crop.project((-100., -25.)), (0., 0.));
}

#[test]
fn component_opacity_is_independent_of_global_opacity_and_emf_rejects_partial_ink() {
    let shape = triangle();
    let style = Style {
        opacity: Some(0.8),
        stroke_opacity: Some(0.5),
        fill_opacity: Some(0.25),
        ..Style::default()
    };
    let nodes = || [(&shape, (0., 0.), &style)].into_iter();
    let svg = crate::publication::svg(nodes(), crate::Format::Svg).unwrap();
    assert!(svg.contains(r#"opacity="0.8""#));
    assert!(svg.contains(r#"fill-opacity="0.25" stroke-opacity="0.5""#));
    let pdf = String::from_utf8(pdf(nodes()).unwrap()).unwrap();
    assert!(pdf.contains("/ca 0.250000 /CA 0.500000"));
    assert!(pdf.contains("/CA 0.800000 /ca 0.800000"));
    assert!(pdf.contains("/S /Transparency"));
    let tikz = crate::tikz::write(nodes(), crate::MathFont::default()).unwrap();
    assert!(tikz.contains("transparency group,opacity=0.8"));
    assert!(tikz.contains("fill opacity=0.25,draw opacity=0.5"));
    assert_eq!(emf(nodes()).unwrap_err(), msg::emf_transparency());
    let invisible_fill = Style {
        fill_opacity: Some(0.),
        ..Style::default()
    };
    assert!(emf([(&shape, (0., 0.), &invisible_fill)].into_iter()).is_ok());
    let invisible_stroke = Style {
        stroke_opacity: Some(0.),
        ..Style::default()
    };
    assert!(emf([(&shape, (0., 0.), &invisible_stroke)].into_iter()).is_ok());
    let invisible_all = Style {
        fill_opacity: Some(0.),
        stroke_opacity: Some(0.),
        opacity: Some(0.5),
        ..Style::default()
    };
    assert!(emf([(&shape, (0., 0.), &invisible_all)].into_iter()).is_ok());
}

fn pdf_font_programs(doc: &str) -> Vec<Vec<u8>> {
    doc.split("/Filter /ASCIIHexDecode ")
        .skip(1)
        .map(|part| {
            let hex = part
                .split_once("stream\n")
                .unwrap()
                .1
                .split_once('>')
                .unwrap()
                .0;
            assert_eq!(hex.len() % 2, 0);
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        })
        .filter(|bytes: &Vec<u8>| bytes.starts_with(&[0, 1, 0, 0]))
        .collect()
}

#[test]
fn pdf_native_words_are_visible_cid_truetype_with_exact_unicode_clusters() {
    use crate::labels::{Content, Label};
    use skrifa::{raw::TableProvider, FontRef};
    use std::collections::BTreeMap;
    let source = "中文科学 GraphType AV office 123.45 café e\u{301}";
    let native = Paint::Label(
        Label::new(
            Content::Plain(source.into(), 30.),
            "#252d41".into(),
            crate::MathFont::default(),
        )
        .unwrap(),
    );
    let formula = Paint::Label(
        Label::new(
            Content::Formula("x^2".into(), 28.),
            "#252d41".into(),
            crate::MathFont::default(),
        )
        .unwrap(),
    );
    let style = Style::default();
    let bytes = pdf([
        (&native, (40., 100.), &style),
        (&formula, (40., 180.), &style),
    ]
    .into_iter())
    .unwrap();
    let doc = String::from_utf8(bytes).unwrap();
    assert!(
        doc.contains("/Subtype /CIDFontType2")
            && doc.contains("/FontFile2")
            && doc.contains("/CIDToGIDMap /Identity")
    );
    assert!(
        !doc.contains("/Subtype /Type3")
            && !doc.contains("/Subtype /Image")
            && !doc.contains("/ActualText")
            && !doc.contains("3 Tr")
    );
    assert_eq!(doc.matches("BT /T0").count(), 1); // one visible shaped text run
    assert!(doc.contains("<006600660069>")); // ffi shaped as one ligature cluster
    assert!(doc.contains("<00650301>")); // preserve the original decomposed Unicode
    let mut map = BTreeMap::new();
    let mut active = false;
    for line in doc.lines() {
        if line == "endcmap" {
            break; // Only the first (native TrueType) font's character map.
        }
        if line.ends_with("beginbfchar") {
            active = true;
            continue;
        }
        if line == "endbfchar" {
            active = false;
            continue;
        }
        if active {
            let (from, to) = line
                .trim_start_matches('<')
                .trim_end_matches('>')
                .split_once("> <")
                .unwrap();
            let units = (0..to.len())
                .step_by(4)
                .map(|i| u16::from_str_radix(&to[i..i + 4], 16).unwrap())
                .collect::<Vec<_>>();
            map.insert(from, String::from_utf16(&units).unwrap());
        }
    }
    let text = doc
        .split_once(" Tm [")
        .unwrap()
        .1
        .split_once("] TJ ET")
        .unwrap()
        .0;
    let recovered = text
        .split('<')
        .skip(1)
        .map(|part| map[part.split_once('>').unwrap().0].as_str())
        .collect::<String>();
    assert_eq!(recovered, source);
    let fonts = pdf_font_programs(&doc);
    assert_eq!(fonts.len(), 1);
    let font = FontRef::new(&fonts[0]).unwrap();
    assert_eq!(font.head().unwrap().units_per_em(), 8192);
    assert!(font.glyf().is_ok() && font.loca(None).is_ok() && font.fvar().is_err());
    assert_eq!(font.os2().unwrap().fs_type(), 0);
    assert_eq!(
        usize::from(font.maxp().unwrap().num_glyphs()),
        map.len() + 1
    );
    assert!(font.cmap().is_ok() && font.name().is_ok() && font.hmtx().is_ok());
    assert!(doc.contains("/Subtype /CIDFontType0C") && doc.contains("/FontFile3"));
    assert_eq!(decode_math_pdf(&doc), "x2"); // visible mathematical glyphs, not a second text layer
}

#[test]
fn pdf_weight_color_rotation_transparency_and_crop_remain_real_text() {
    use crate::labels::{Content, Label};
    use crate::publication::Sheet;
    use skrifa::{raw::TableProvider, FontRef};
    let math = crate::MathFont::default();
    let mut rotated = Label::new(
        Content::Plain("Rotated 中文".into(), 24.),
        "#0055aa".into(),
        math,
    )
    .unwrap();
    rotated.rotation = 35.;
    let rotated = Paint::Label(rotated);
    let mixed = Paint::Label(
        Label::new(
            Content::Formula(r"\text{中文}\textbf{加粗中文}+x^2".into(), 28.),
            "#303030".into(),
            math,
        )
        .unwrap(),
    );
    let hidden = Paint::Label(
        Label::new(Content::Plain("ZZZZZ".into(), 24.), "#303030".into(), math).unwrap(),
    );
    let alpha = Style {
        opacity: Some(0.6),
        ..Style::default()
    };
    let style = Style::default();
    let sheet = Sheet::new([0., 0., 400., 300.], Some(800.)).unwrap();
    let doc = String::from_utf8(
        pdf_in(
            [
                (&rotated, (40., 40.), &alpha),
                (&mixed, (40., 200.), &style),
                (&hidden, (900., 900.), &style),
            ]
            .into_iter(),
            sheet,
        )
        .unwrap(),
    )
    .unwrap();
    assert!(doc.contains("/MediaBox [0 0 600 450]"));
    assert!(
        doc.contains("/CA 0.600000 /ca 0.600000") && doc.contains("/Group << /S /Transparency")
    );
    assert!(doc.contains("0.00000 0.33333 0.66667 rg"));
    assert!(doc.contains("0.8191520443 0.5735764364 0.5735764364 -0.8191520443"));
    assert!(!doc.contains("<005A>")); // no searchable out-of-region content
    let fonts = pdf_font_programs(&doc);
    assert_eq!(fonts.len(), 2);
    let mut weights = fonts
        .iter()
        .map(|bytes| {
            FontRef::new(bytes)
                .unwrap()
                .os2()
                .unwrap()
                .us_weight_class()
        })
        .collect::<Vec<_>>();
    weights.sort_unstable();
    assert_eq!(weights, [400, 700]);
    assert!(
        doc.contains("/AAAAAA+GraphTypeText-400-UCS")
            && doc.contains("/AAAAAB+GraphTypeText-700-UCS")
    );
    let offset = doc.lines().rev().nth(1).unwrap().parse::<usize>().unwrap();
    let mut lines = doc[offset..].lines();
    assert_eq!(lines.next(), Some("xref"));
    let count = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<usize>()
        .unwrap();
    for (i, reference) in lines.skip(1).take(count - 1).enumerate() {
        let at = reference[..10].parse::<usize>().unwrap();
        assert!(doc[at..].starts_with(&format!("{} 0 obj", i + 1)));
    }
}

// Reconstruct only actual mathematical text operators through their own
// ToUnicode maps. This catches both incorrect glyph-slot mappings and PDF
// resource mismatches without relying on external PDF viewers in Cargo tests.
fn decode_math_pdf(doc: &str) -> String {
    use std::collections::BTreeMap;
    let mut maps = BTreeMap::<usize, BTreeMap<u16, String>>::new();
    let mut current = None;
    let mut active = false;
    for line in doc.lines() {
        if let Some(name) = line.strip_prefix("/CMapName /") {
            current = name
                .split_once("+GraphTypeMath-")
                .and_then(|(_, s)| s.split_once("-UCS"))
                .and_then(|(index, _)| index.parse::<usize>().ok())
                .map(|i| i - 1);
            continue;
        }
        if line.ends_with("beginbfchar") {
            active = true;
            continue;
        } else if line == "endbfchar" || line == "endcmap" {
            active = false;
            continue;
        }
        if let Some(index) = current.filter(|_| active) {
            let Some((a, b)) = line
                .trim_start_matches('<')
                .trim_end_matches('>')
                .split_once("> <")
            else {
                continue;
            };
            let cid = u16::from_str_radix(a, 16).unwrap();
            let units = (0..b.len())
                .step_by(4)
                .map(|i| u16::from_str_radix(&b[i..i + 4], 16).unwrap())
                .collect::<Vec<_>>();
            maps.entry(index)
                .or_default()
                .insert(cid, String::from_utf16(&units).unwrap());
        }
    }
    let mut result = String::new();
    for line in doc.lines() {
        if let Some(tail) = line.strip_prefix("BT /M") {
            let index = tail
                .split_whitespace()
                .next()
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let (_, cid) = line.split_once(" Tm <").unwrap();
            let (cid, _) = cid.split_once("> Tj ET").unwrap();
            result.push_str(&maps[&index][&u16::from_str_radix(cid, 16).unwrap()]);
        }
    }
    result
}

#[test]
fn pdf_actual_curve_labels_and_axis_ticks_use_selectable_math_fonts() {
    use crate::{DisplayList, MathFont, Scene};
    let mut doc: crate::Document =
        serde_json::from_str(include_str!("../../examples/curves.gtype")).unwrap();
    for font in [MathFont::ComputerModern, MathFont::Times] {
        doc.math_font = font;
        let scene = Scene::open(doc.clone()).unwrap();
        let page = DisplayList::build(&scene, None).unwrap();
        let pdf = String::from_utf8(page.pdf().unwrap()).unwrap();
        let mapped = decode_math_pdf(&pdf);
        for text in [
            "ellipse",
            "lissajous",
            "rose",
            "cardioid",
            "cos",
            "sin",
            "θ",
            "−2",
            "⋅",
            "1.5",
        ] {
            assert!(
                mapped.contains(text),
                "{font:?} does not embed {text}: {mapped}"
            );
        }
        assert!(
            pdf.contains("/CIDFontType0C")
                && pdf.contains("/FontFile3")
                && pdf.contains("/ToUnicode")
        );
        assert!(
            !pdf.contains("/Subtype /Type3")
                && !pdf.contains("/ActualText")
                && !pdf.contains("3 Tr")
        );
        assert!(!pdf.contains("/Subtype /Image") && !pdf.contains("GraphTypeText"));
        assert!(pdf.contains("/MAAAAA+GraphTypeMath-1"));
    }
}

#[test]
fn pdf_math_symbols_mixed_text_and_path_fallback_preserve_scope() {
    use crate::labels::{Content, Label};
    use crate::{publication::Sheet, MathFont};
    for font in [MathFont::ComputerModern, MathFont::Times] {
        let formula = Paint::Label(Label::new(
            Content::Formula(r"\alpha+\theta\leq\pi,\sqrt{x}+\frac12+\sum_{k=0}^n k+\int_0^1 x\,dx,\mathbb{R}\mathcal{L}\mathfrak{g}".into(), 24.),
            "#252d41".into(), font).unwrap());
        let fallback = Paint::Label(
            Label::new(
                // RSFS source license is not explicitly resolved in the pinned
                // manifest. Keep the authentic outline rather than invent glyphs.
                Content::Formula(r"\mathscr{F}".into(), 24.),
                "#252d41".into(),
                font,
            )
            .unwrap(),
        );
        let far = Paint::Label(
            Label::new(Content::Formula("ZZZ".into(), 24.), "#252d41".into(), font).unwrap(),
        );
        let style = Style::default();
        let sheet = Sheet::new([0., 0., 1600., 200.], None).unwrap();
        let pdf = String::from_utf8(
            pdf_in(
                [
                    (&formula, (40., 50.), &style),
                    (&fallback, (40., 150.), &style),
                    (&far, (4000., 6000.), &style),
                ]
                .into_iter(),
                sheet,
            )
            .unwrap(),
        )
        .unwrap();
        let mapped = decode_math_pdf(&pdf);
        for ch in ['α', 'θ', '≤', 'π', '√', '∑', '∫', 'ℝ', 'ℒ', '𝔤', '1', '2'] {
            assert!(mapped.contains(ch), "{font:?}: missing {ch} in {mapped}");
        }
        assert!(!mapped.contains('Z') && !mapped.contains('F'));
        assert!(!pdf.contains("<005A>"));
        assert!(pdf.contains(" c\n") && pdf.contains("\nf\n")); // unmapped glyph remains authentic vector ink
        assert!(!pdf.contains("/Subtype /Type3") && !pdf.contains("/ActualText"));
    }
}

#[test]
fn pdf_cm_negated_equality_is_a_visible_two_glyph_semantic_span() {
    use crate::labels::{Content, Label};
    let formula = Paint::Label(
        Label::new(
            Content::Formula(r"\alpha\neq\beta".into(), 24.),
            "#252d41".into(),
            crate::MathFont::ComputerModern,
        )
        .unwrap(),
    );
    let style = Style::default();
    let pdf =
        String::from_utf8(pdf([(&formula, (40., 60.), &style)].into_iter()).unwrap()).unwrap();
    let span = pdf
        .split_once("/Span << /ActualText <FEFF2260> >> BDC\n")
        .unwrap()
        .1
        .split_once("EMC\n")
        .unwrap()
        .0;
    assert_eq!(span.matches(" Tj ET").count(), 2);
    assert!(pdf.contains("<0338>") && pdf.contains("<003D>"));
    assert!(!pdf.contains("3 Tr") && !pdf.contains("/Subtype /Type3"));
}
