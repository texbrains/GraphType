//! Minimal CID-keyed CFF1 writer for the exact cubic outlines of the pinned
//! mathematical layout engine. Adobe TN #5176 and #5177. No raster glyphs,
//! platform font substitution, Type3, or invisible overlay is involved.
use crate::{messages as msg, vector};
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape};
use typeset::view::PathCommand;

const UPEM: f64 = 1000.;

fn err(reason: &str) -> String {
    msg::subset_failed("GraphType math PDF", reason)
}

// DICT integers always use the five-byte encoding, so offset operands never
// change the length of a DICT between measuring and writing it.
fn dict_int(out: &mut Vec<u8>, value: i32) {
    out.push(29);
    out.extend(value.to_be_bytes());
}

fn dict(out: &mut Vec<u8>, values: &[i32], op: &[u8]) {
    for &v in values {
        dict_int(out, v);
    }
    out.extend(op);
}

fn offset(value: usize) -> Result<i32, String> {
    i32::try_from(value).map_err(|_| err("CFF offset overflow"))
}

// INDEX with fixed four-byte offsets (one-based). The empty case has no
// offSize/offsets. Every individual font has fewer than 65535 entries.
fn index(items: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    let count = u16::try_from(items.len()).map_err(|_| err("Too many CFF entries"))?;
    let mut bytes = count.to_be_bytes().to_vec();
    if count != 0 {
        bytes.push(4);
        let mut cursor = 1usize;
        bytes.extend(1u32.to_be_bytes());
        for item in items {
            cursor = cursor
                .checked_add(item.len())
                .ok_or_else(|| err("CFF INDEX overflow"))?;
            bytes.extend(
                u32::try_from(cursor)
                    .map_err(|_| err("CFF INDEX overflow"))?
                    .to_be_bytes(),
            );
        }
        for item in items {
            bytes.extend(item);
        }
    }
    Ok(bytes)
}

fn fixed(value: f64) -> Result<i32, String> {
    let v = (value * 65536.).round();
    if !v.is_finite() || v < f64::from(i32::MIN) || v > f64::from(i32::MAX) {
        return Err(err("CFF coordinate overflow"));
    }
    Ok(v as i32)
}

// Type2 operands: compact integer encodings for integer offsets, or
// signed 16.16 for all fractional values. No quantization beyond 1/65536 unit.
fn number(out: &mut Vec<u8>, value: i32) {
    let integer = value >> 16;
    if value & 0xFFFF != 0 {
        out.push(255);
        out.extend(value.to_be_bytes());
    } else if (-107..=107).contains(&integer) {
        out.push((integer + 139) as u8);
    } else if (108..=1131).contains(&integer) {
        let n = integer - 108;
        out.extend([247 + (n / 256) as u8, (n % 256) as u8]);
    } else if (-1131..=-108).contains(&integer) {
        let n = -integer - 108;
        out.extend([251 + (n / 256) as u8, (n % 256) as u8]);
    } else {
        out.push(28);
        out.extend((integer as i16).to_be_bytes());
    }
}

#[derive(Clone)]
pub(super) struct CharString {
    pub width: f64,
    pub bbox: Rect,
    pub program: Vec<u8>,
}

impl CharString {
    pub fn new(commands: &[PathCommand], upem: f64, width: f64) -> Result<Self, String> {
        let factor = UPEM / upem;
        // vector::outline raises quadratics to equivalent cubics and retains
        // contour direction. This is the same geometry as PDF path painting.
        let bez: BezPath = vector::outline(commands, Affine::scale(factor));
        if !bez.is_finite() || !width.is_finite() || width < 0. {
            return Err(err("Invalid mathematical outline"));
        }
        let w = fixed(width)?;
        let mut program = Vec::new();
        number(&mut program, w);
        let mut current = (0_i32, 0_i32);
        let mut start = Point::ZERO;
        let mut previous = Point::ZERO;
        let mut point = |out: &mut Vec<u8>, p: Point| -> Result<(), String> {
            let dest = (fixed(p.x)?, fixed(p.y)?);
            let delta = (dest.0.checked_sub(current.0), dest.1.checked_sub(current.1));
            number(out, delta.0.ok_or_else(|| err("CFF x delta overflow"))?);
            number(out, delta.1.ok_or_else(|| err("CFF y delta overflow"))?);
            current = dest;
            Ok(())
        };
        for el in bez.elements() {
            match *el {
                PathEl::MoveTo(p) => {
                    point(&mut program, p)?;
                    program.push(21); // rmoveto (width on first use)
                    start = p;
                    previous = p;
                }
                PathEl::LineTo(p) => {
                    point(&mut program, p)?;
                    program.push(5); // rlineto
                    previous = p;
                }
                PathEl::CurveTo(a, b, p) => {
                    point(&mut program, a)?;
                    point(&mut program, b)?;
                    point(&mut program, p)?;
                    program.push(8); // rrcurveto
                    previous = p;
                }
                PathEl::ClosePath => {
                    // Type2 implicitly closes each filled contour. Its
                    // current point remains at the last encoded vertex.
                    // Explicitly closing also preserves subsequent paths
                    // that expect SVG's current point to be the start.
                    if previous != start {
                        point(&mut program, start)?;
                        program.push(5);
                        previous = start;
                    }
                }
                PathEl::QuadTo(..) => unreachable!("quadratics raised to cubics"),
            }
        }
        program.push(14); // endchar
        Ok(Self {
            width: f64::from(w) / 65536.,
            bbox: bez.bounding_box(),
            program,
        })
    }
}

pub(super) fn compile(
    name: &str,
    notice: &str,
    glyphs: &[CharString],
    bbox: Rect,
) -> Result<Vec<u8>, String> {
    let count = u16::try_from(glyphs.len() + 1).map_err(|_| err("Too many mathematical glyphs"))?;
    let names = index(&[name.as_bytes().to_vec()])?;
    // SIDs 391 and later are String INDEX entries. ROS declares exactly the
    // Identity CID collection implicit in this finite font subset.
    let strings = index(&[
        b"Adobe".to_vec(),
        b"Identity".to_vec(),
        name.as_bytes().to_vec(),
        notice.as_bytes().to_vec(),
    ])?;
    let top = |charset: i32, chars: i32, fd_array: i32, fd_select: i32| {
        let mut d = Vec::new();
        dict(&mut d, &[391, 392, 0], &[12, 30]); // ROS must come first
        dict(&mut d, &[394], &[1]); // Notice
        dict(
            &mut d,
            &[
                bbox.x0.floor() as i32,
                bbox.y0.floor() as i32,
                bbox.x1.ceil() as i32,
                bbox.y1.ceil() as i32,
            ],
            &[5], // FontBBox in character space
        );
        dict(&mut d, &[i32::from(count)], &[12, 34]); // CIDCount
        dict(&mut d, &[charset], &[15]);
        dict(&mut d, &[chars], &[17]);
        dict(&mut d, &[fd_array], &[12, 36]);
        dict(&mut d, &[fd_select], &[12, 37]);
        d
    };
    // Charset format 0: gid i has CID i. Format 3 FDSelect gives all glyphs
    // the single Font DICT of this source face. There are no subroutines.
    let mut charset = vec![0];
    for cid in 1..count {
        charset.extend(cid.to_be_bytes());
    }
    let mut select = vec![3, 0, 1, 0, 0, 0];
    select.extend(count.to_be_bytes());
    let mut programs = vec![vec![14]]; // .notdef is empty
    programs.extend(glyphs.iter().map(|g| g.program.clone()));
    let chars = index(&programs)?;
    let mut private = Vec::new();
    dict(&mut private, &[0], &[20]); // defaultWidthX
    dict(&mut private, &[0], &[21]); // nominalWidthX
    let font_dict = |private_offset: i32| {
        let mut f = Vec::new();
        dict(&mut f, &[393], &[12, 38]); // FontName
        dict(&mut f, &[private.len() as i32, private_offset], &[18]);
        f
    };
    let top_len = index(&[top(0, 0, 0, 0)])?.len();
    let fd_len = index(&[font_dict(0)])?.len();
    let charset_offset = 4 + names.len() + top_len + strings.len() + 2;
    let select_offset = charset_offset + charset.len();
    let chars_offset = select_offset + select.len();
    let fd_offset = chars_offset + chars.len();
    let private_offset = fd_offset + fd_len;
    let top = index(&[top(
        offset(charset_offset)?,
        offset(chars_offset)?,
        offset(fd_offset)?,
        offset(select_offset)?,
    )])?;
    let fd_array = index(&[font_dict(offset(private_offset)?)])?;
    let mut result = vec![1, 0, 4, 4];
    result.extend(names);
    result.extend(top);
    result.extend(strings);
    result.extend([0, 0]); // Global Subrs INDEX
    debug_assert_eq!(result.len(), charset_offset);
    result.extend(charset);
    result.extend(select);
    result.extend(chars);
    result.extend(fd_array);
    debug_assert_eq!(result.len(), private_offset);
    result.extend(private);
    Ok(result)
}
