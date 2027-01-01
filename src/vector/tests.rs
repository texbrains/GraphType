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
    let tikz = crate::tikz::write_in(nodes(), sheet).unwrap();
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
    let tikz = crate::tikz::write(nodes()).unwrap();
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
