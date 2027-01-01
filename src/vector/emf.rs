//! EMF+ Dual (MS-EMF and MS-EMFPLUS). Each shape is represented by both
//! antialiased, floating-point GDI+ paths and classic GDI vector records.
//! No embedded bitmaps or platform-specific font dependencies.
use super::{draw, msg, page_path, BezPath, Color, Node, PathEl, Shape, Stroke};
use crate::publication::Sheet;
use kurbo::Rect;

// Logical units per CSS pixel in MM_ANISOTROPIC. Preserve small glyph features
// and fractional pen widths without enlarging the physical document.
const UNITS: u32 = 64;
// Advertise a 384-dpi reference device without changing the physical page.
// Bitmap-only viewers therefore have a larger intrinsic preview, while both
// vector representations still scale to the actual destination device.
const PREVIEW_SCALE: u32 = 4;
const DPI: u32 = 96 * PREVIEW_SCALE;
const PLUS_VERSION: u32 = 0xDBC0_1002;
const BRUSH: u32 = 1;
const PEN: u32 = 2;
const SELECT_OBJECT: u32 = 37;
const DELETE_OBJECT: u32 = 40;

fn coord(value: f64) -> u32 {
    (value * f64::from(UNITS)).round() as i32 as u32
}

fn argb(c: Color) -> u32 {
    u32::from_be_bytes([255, c.red, c.green, c.blue])
}

fn float(v: f64) -> u32 {
    (v as f32).to_bits()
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

    // MS-EMFPLUS §2.3: EMR_COMMENT contains the EMF+ signature followed by
    // complete, DWORD-aligned records (12-byte header + payload).
    fn plus(&mut self, kind: u16, flags: u16, payload: &[u32]) {
        let data_size = 4 * payload.len() as u32;
        let mut words = vec![
            16 + data_size,
            0x2B46_4D45,
            u32::from(kind) | (u32::from(flags) << 16),
            12 + data_size,
            data_size,
        ];
        words.extend_from_slice(payload);
        self.add(70, &words);
    }

    fn plus_path(&mut self, path: &BezPath, fill: Option<Color>, stroke: Option<&Stroke>) {
        // EmfPlusPath with absolute floating-point points and nonzero winding.
        let mut points = Vec::new();
        let mut kinds: Vec<u8> = Vec::new();
        fn point(points: &mut Vec<u32>, kinds: &mut Vec<u8>, p: kurbo::Point, kind: u8) {
            points.extend([float(p.x), float(p.y)]);
            kinds.push(kind);
        }
        for el in path {
            match el {
                PathEl::MoveTo(p) => point(&mut points, &mut kinds, p, 0),
                PathEl::LineTo(p) => point(&mut points, &mut kinds, p, 1),
                PathEl::CurveTo(a, b, c) => {
                    point(&mut points, &mut kinds, a, 3);
                    point(&mut points, &mut kinds, b, 3);
                    point(&mut points, &mut kinds, c, 3);
                }
                PathEl::ClosePath => {
                    if let Some(kind) = kinds.last_mut() {
                        *kind |= 0x80;
                    }
                }
                PathEl::QuadTo(..) => unreachable!("quadratics already raised to cubics"),
            }
        }
        let mut data = vec![PLUS_VERSION, kinds.len() as u32, 0x2000];
        data.extend(points);
        for chunk in kinds.chunks(4) {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            data.push(u32::from_le_bytes(word));
        }
        self.plus(0x4008, 0x0300, &data); // Object: Path, slot 0
        if let Some(color) = fill {
            self.plus(0x4014, 0x8000, &[argb(color)]); // FillPath, solid ARGB
        }
        if let Some(pen) = stroke {
            // PenData: round join, flat caps (defaults), optional dash array in
            // multiples of pen width. Solid brush payload follows the pen data.
            let dashed = !pen.dash.is_empty();
            let mut data = vec![
                PLUS_VERSION,
                0,
                8 | if dashed { 0x180 } else { 0 },
                0,
                float(pen.width),
                2,
            ];
            if dashed {
                data.extend([0, pen.dash.len() as u32]); // offset and count
                data.extend(pen.dash.iter().map(|d| float(d / pen.width)));
            }
            data.extend([PLUS_VERSION, 0, argb(pen.color)]);
            self.plus(0x4008, 0x0201, &data); // Object: Pen, slot 1
            self.plus(0x4015, 0, &[1]); // DrawPath, path 0, pen 1
        }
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
        let rect = [bounds.x0, bounds.y0, bounds.x1, bounds.y1]
            .map(|v| (v * f64::from(PREVIEW_SCALE)) as i32 as u32);
        self.plus_path(path, fill, stroke.as_ref());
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
    write_in(nodes, Sheet::default())
}

pub(crate) fn write_in<'a>(
    nodes: impl Iterator<Item = Node<'a>>,
    sheet: Sheet,
) -> Result<Vec<u8>, String> {
    let mut file = Records::default();
    // Quantize the reference device only. The crop and ink keep their floating-
    // point dimensions and retain a 384-dpi preview in compatible readers.
    let pixels = |size: f64| (size * f64::from(PREVIEW_SCALE)).round() as u32;
    let width = pixels(sheet.width);
    let height = pixels(sheet.height);
    let frame = |size: f64| {
        (((size * f64::from(PREVIEW_SCALE)) - 1.) * 2540. / f64::from(DPI)).round() as u32
    };
    let (frame_width, frame_height) = (frame(sheet.width), frame(sheet.height));
    if frame_width == 0 || frame_height == 0 {
        return Err(msg::vector_dimensions().into());
    }
    file.add(
        1,
        &[
            0,
            0,
            width - 1,
            height - 1,
            0,
            0,
            frame_width,
            frame_height,
            0x464D_4520,
            0x0001_0000,
            0,
            0,
            3,
            0,
            0,
            0,
            1920 * PREVIEW_SCALE,
            960 * PREVIEW_SCALE,
            508,
            254,
        ],
    );
    file.plus(0x4001, 1, &[PLUS_VERSION, 1, DPI, DPI]); // Dual header
    file.plus(0x4030, 2, &[float(f64::from(PREVIEW_SCALE))]); // PageUnitPixel
    file.plus(0x401e, 9, &[]); // SmoothingModeAntiAlias
    file.plus(0x4022, 2, &[]); // PixelOffsetModeHighQuality
    file.plus(0x4032, 0, &[0, 0, float(sheet.width), float(sheet.height)]); // SetClipRect
    file.add(17, &[8]); // SETMAPMODE
    file.add(9, &[UNITS, UNITS]); // SETWINDOWEXTEX
    file.add(11, &[PREVIEW_SCALE, PREVIEW_SCALE]); // SETVIEWPORTEXTEX
    file.add(18, &[1]); // transparent dash gaps
    file.add(19, &[2]); // nonzero winding
    file.add(30, &[0, 0, coord(sheet.width), coord(sheet.height)]); // INTERSECTCLIPRECT
    let page = Rect::new(0., 0., sheet.width, sheet.height).to_path(0.);
    file.paint(&page, Some(Color::white()), None)?;
    for node in nodes {
        let global = node.2.opacity.unwrap_or(1.);
        if global == 0. {
            continue;
        }
        let (fill, stroke) = node.0.component_alpha(node.2);
        draw(node, |p, f, pen| {
            let f = f.filter(|_| fill != 0.);
            let pen = pen.filter(|_| stroke != 0.);
            if f.is_none() && pen.is_none() {
                return Ok(());
            }
            if global != 1. || (f.is_some() && fill != 1.) || (pen.is_some() && stroke != 1.) {
                return Err(msg::emf_transparency().into());
            }
            let (path, pen) = page_path(p, pen, sheet);
            file.paint(&path, f, pen)
        })?;
    }
    file.plus(0x4002, 0, &[]); // EMF+ EOF
    file.add(14, &[0, 16, 20]); // EOF
    let length = u32::try_from(file.bytes.len()).map_err(|_| msg::vector_dimensions())?;
    file.bytes[48..52].copy_from_slice(&length.to_le_bytes());
    file.bytes[52..56].copy_from_slice(&file.count.to_le_bytes());
    Ok(file.bytes)
}
