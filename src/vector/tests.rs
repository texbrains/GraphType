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
    assert_eq!((word(16), word(20)), (899, 639));
    // GDI+ recovers the inclusive pixel bounds from the physical frame.
    let pixels = |end: u32| (end * 96 + 1270) / 2540 + 1;
    assert_eq!((pixels(word(32)), pixels(word(36))), (900, 640));
    let mut records = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        let len = word(pos + 4) as usize;
        assert!(len >= 8 && len.is_multiple_of(4));
        records.push(word(pos));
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
    style.opacity = Some(0.75);
    assert_eq!(
        emf([(&shape, (0., 0.), &style)].into_iter()).unwrap_err(),
        msg::emf_transparency()
    );
}
