//! Classic MS-EMF. Encode GDI records in Rust so the same file can be
//! produced on each platform. Each path holds all contours of a glyph.
use super::{draw, msg, BezPath, Color, Node, PathEl, Shape, Stroke};
use kurbo::Rect;

// Logical units per CSS pixel in MM_ANISOTROPIC. Preserve small glyph features
// and fractional pen widths without enlarging the physical document.
const UNITS: u32 = 64;
const BRUSH: u32 = 1;
const PEN: u32 = 2;
const SELECT_OBJECT: u32 = 37;
const DELETE_OBJECT: u32 = 40;

fn coord(value: f64) -> u32 {
    (value * f64::from(UNITS)).round() as i32 as u32
}

fn colorref(c: Color) -> u32 {
    u32::from_le_bytes([c.red, c.green, c.blue, 0])
}

#[derive(Default)]
struct Records {
    bytes: Vec<u8>,
    count: u32,
}

impl Records {
    fn add(&mut self, kind: u32, payload: &[u32]) {
        self.bytes.extend(kind.to_le_bytes());
        self.bytes
            .extend((8 + 4 * payload.len() as u32).to_le_bytes());
        self.bytes
            .extend(payload.iter().flat_map(|word| word.to_le_bytes()));
        self.count += 1;
    }

    fn pen(&mut self, stroke: &Stroke) {
        // EMR_EXTCREATEPEN, geometric pen with flat caps, round joins and
        // optional custom dashes. No bitmap in the brush.
        let style = 0x10200 | if stroke.dash.is_empty() { 0 } else { 7 };
        let mut pen = vec![
            PEN,
            0,
            0,
            0,
            0,
            style,
            coord(stroke.width),
            0,
            colorref(stroke.color),
            0,
            stroke.dash.len() as u32,
        ];
        pen.extend(stroke.dash.iter().copied().map(coord));
        self.add(95, &pen);
        self.add(SELECT_OBJECT, &[PEN]);
    }

    fn paint(
        &mut self,
        path: &BezPath,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    ) -> Result<(), String> {
        let radius = stroke.as_ref().map_or(0., |pen| pen.width * 0.5);
        let bounds = path.control_box().inflate(radius, radius).expand();
        // GDI accepts signed 27-bit logical coordinates.
        if !path.is_finite()
            || [bounds.x0, bounds.y0, bounds.x1, bounds.y1]
                .iter()
                .any(|v| v.abs() * f64::from(UNITS) >= (1 << 26) as f64)
        {
            return Err(msg::vector_dimensions().into());
        }
        let rect = [bounds.x0, bounds.y0, bounds.x1, bounds.y1].map(|v| v as i32 as u32);
        if let Some(brush) = fill {
            self.add(39, &[BRUSH, 0, colorref(brush), 0]); // CREATEBRUSHINDIRECT
            self.add(SELECT_OBJECT, &[BRUSH]);
        }
        if let Some(stroke) = &stroke {
            self.pen(stroke);
        }
        self.add(59, &[]); // BEGINPATH
        for el in path {
            match el {
                PathEl::MoveTo(p) => self.add(27, &[coord(p.x), coord(p.y)]),
                PathEl::LineTo(p) => self.add(54, &[coord(p.x), coord(p.y)]),
                PathEl::CurveTo(a, b, c) => {
                    let [l, t, r, btm] = rect;
                    self.add(
                        5,
                        &[
                            l,
                            t,
                            r,
                            btm,
                            3,
                            coord(a.x),
                            coord(a.y),
                            coord(b.x),
                            coord(b.y),
                            coord(c.x),
                            coord(c.y),
                        ],
                    ); // POLYBEZIERTO
                }
                PathEl::ClosePath => self.add(61, &[]),
                PathEl::QuadTo(..) => unreachable!("quadratics already raised to cubics"),
            }
        }
        self.add(60, &[]); // ENDPATH
        let operation = match (fill, &stroke) {
            (Some(_), Some(_)) => 63, // STROKEANDFILLPATH
            (Some(_), None) => 62,    // FILLPATH
            _ => 64,                  // STROKEPATH
        };
        self.add(operation, &rect);
        // Restore stock objects before recycling the two handles.
        if fill.is_some() {
            self.add(SELECT_OBJECT, &[0x8000_0000]); // WHITE_BRUSH
            self.add(DELETE_OBJECT, &[BRUSH]);
        }
        if stroke.is_some() {
            self.add(SELECT_OBJECT, &[0x8000_0007]); // BLACK_PEN
            self.add(DELETE_OBJECT, &[PEN]);
        }
        Ok(())
    }
}

pub(crate) fn write<'a>(nodes: impl Iterator<Item = Node<'a>>) -> Result<Vec<u8>, String> {
    let mut file = Records::default();
    // Header and device metrics. The frame is measured in hundredths of a
    // millimetre. 1920 x 960 device pixels span 508 x 254 mm at 96 dpi.
    // The right/bottom device pixels are inclusive in GDI playback.
    let frame = |last_pixel: u32| (last_pixel * 2540 + 48) / 96;
    file.add(
        1,
        &[
            0,
            0,
            899,
            639,
            0,
            0,
            frame(899),
            frame(639),
            0x464D_4520,
            0x0001_0000,
            0,
            0,
            3,
            0,
            0,
            0,
            1920,
            960,
            508,
            254,
        ],
    );
    file.add(17, &[8]); // SETMAPMODE
    file.add(9, &[UNITS, UNITS]); // SETWINDOWEXTEX
    file.add(11, &[1, 1]); // SETVIEWPORTEXTEX
    file.add(18, &[1]); // transparent dash gaps
    file.add(19, &[2]); // nonzero winding
    file.add(30, &[0, 0, 900 * UNITS, 640 * UNITS]); // INTERSECTCLIPRECT
    let page = Rect::new(0., 0., 900., 640.).to_path(0.);
    file.paint(&page, Some(Color::white()), None)?;
    for node in nodes {
        match node.2.opacity.unwrap_or(1.) {
            0. => continue,
            1. => draw(node, |p, f, s| file.paint(p, f, s))?,
            _ => return Err(msg::emf_transparency().into()),
        }
    }
    file.add(14, &[0, 16, 20]); // EOF
    let length = u32::try_from(file.bytes.len()).map_err(|_| msg::vector_dimensions())?;
    file.bytes[48..52].copy_from_slice(&length.to_le_bytes());
    file.bytes[52..56].copy_from_slice(&file.count.to_le_bytes());
    Ok(file.bytes)
}
