//! Unicode mappings for selected TeX encoding slots, derived from the same
//! pinned profile that produced the positioned outline. Never infer a source
//! character from a visual shape or from a glyph ID that happens to be ASCII.
use super::cff::{self, CharString};
use crate::labels::{Glyph, Path};
use crate::{messages as msg, publication::Sheet, MathFont};
use kurbo::{Affine, Rect, Shape};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    sync::OnceLock,
};
use svgtypes::Color;
use typeset::{
    commands::{self, What},
    render::data::{self, LayoutData},
    tfm::LIST_TAG,
    view::{outline_source, OutlineId},
};

type Slots = BTreeMap<(String, i64), (u8, Option<String>)>;

fn assign(slots: &mut Slots, font: &str, code: i64, value: &str, priority: u8) {
    let name = font.split_whitespace().next().unwrap_or(font);
    let slot = slots
        .entry((name.to_owned(), code))
        .or_insert((priority, Some(value.into())));
    if slot.0 < priority {
        *slot = (priority, Some(value.into()));
    } else if slot.0 == priority && slot.1.as_deref() != Some(value) {
        // Two non-equivalent claims on the same slot: preserve outline,
        // not a guessed Unicode value.
        slot.1 = None;
    }
}

fn canon(c: char) -> String {
    match c {
        '-' | '\u{2212}' => "\u{2212}".into(),
        '*' | '\u{2217}' => "\u{2217}".into(),
        '\u{00b7}' | '\u{22c5}' => "\u{22c5}".into(),
        '|' | '\u{2223}' => "|".into(),
        '\u{2016}' | '\u{2225}' => "\u{2016}".into(),
        _ => c.to_string(),
    }
}

fn families(profile: &LayoutData, family: i64) -> impl Iterator<Item = &String> {
    let f = family.to_string();
    let bold = profile
        .profile
        .bold
        .as_ref()
        .and_then(|b| b.get(&f))
        .and_then(|b| profile.profile.fams.get(&b.to_string()));
    let bold_math = profile.profile.boldmath.as_ref().and_then(|b| b.get(&f));
    profile
        .profile
        .fams
        .get(&f)
        .into_iter()
        .flatten()
        .chain(bold.into_iter().flatten())
        .chain(bold_math.into_iter().flatten())
}

fn put_family(
    slots: &mut Slots,
    profile: &LayoutData,
    family: i64,
    code: i64,
    value: &str,
    priority: u8,
) {
    for font in families(profile, family) {
        let name = font.split_whitespace().next().unwrap_or(font);
        let Some(tfm) = profile.tfm.get(name) else {
            continue;
        };
        let mut slot = code;
        let mut visited = BTreeSet::new();
        while visited.insert(slot) {
            let Some(info) = tfm.chars.get(&slot.to_string()) else {
                break;
            };
            assign(slots, name, slot, value, priority);
            // TeX's next-larger character is the same sign at a larger size.
            // Do not map components of extensible delimiters.
            if info[4] != LIST_TAG {
                break;
            }
            slot = info[5];
        }
    }
}

fn put_code(slots: &mut Slots, profile: &LayoutData, code: i64, value: &str, priority: u8) {
    if (0..0x8000).contains(&code) {
        put_family(
            slots,
            profile,
            (code >> 8) & 15,
            code & 255,
            value,
            priority,
        );
    }
}

fn delimiters(slots: &mut Slots, profile: &LayoutData, code: i64, value: &str, priority: u8) {
    if code >= 0 && code & 0xffffff != 0 {
        let small = code >> 12;
        let large = code & 0xfff;
        if small & 0xfff != 0 {
            put_code(slots, profile, small, value, priority);
        }
        if large != 0 {
            put_code(slots, profile, large, value, priority);
        }
    }
}

fn direct_template(profile: &LayoutData, name: &str) -> Option<(i64, i64)> {
    let list = &profile.templates.get(name)?.mathlist;
    // Strictly one visible glyph. Glue, a fraction or a composed symbol
    // cannot safely be identified with any one component.
    let [atom] = list.as_slice() else {
        return None;
    };
    let nucleus = &atom["nucleus"];
    if nucleus["kind"] != "char" || !atom["sub"].is_null() || !atom["sup"].is_null() {
        return None;
    }
    Some((nucleus["fam"].as_i64()?, nucleus["code"].as_i64()?))
}

fn build_slots(profile: &LayoutData) -> Slots {
    let mut slots = Slots::new();
    for (text, &code) in &profile.meanings.mathcode {
        let mut chars = text.chars();
        let Some(c) = chars.next().filter(|c| c.is_ascii_graphic()) else {
            continue;
        };
        if chars.next().is_some()
            || matches!(
                c,
                '#' | '$' | '%' | '&' | '\\' | '^' | '_' | '{' | '}' | '~' | '`' | '"'
            )
        {
            continue;
        }
        let value = canon(c);
        put_code(&mut slots, profile, code, &value, 5);
        if let Some(&delcode) = profile.meanings.delcode.get(text) {
            delimiters(&mut slots, profile, delcode, &value, 5);
        }
    }
    // Math alphabets: base Latin letters and digits are exactly the profile's
    // OT1 or OML slots. In OT1, the ligatures, Greek capitals and punctuation
    // below have defined encodings; don't assume every ASCII code is OT1.
    for role in ["rm", "mi", "it", "bf", "bm", "sf", "tt"] {
        if let Some(&family) = profile.profile.roles.get(role) {
            for c in ('a'..='z').chain('A'..='Z').chain('0'..='9') {
                put_family(&mut slots, profile, family, c as i64, &c.to_string(), 6);
            }
        }
    }
    for (name, tfm) in &profile.tfm {
        if tfm.coding_scheme.eq_ignore_ascii_case("tex text") {
            for c in "!()+,-./:;=?[]".chars() {
                assign(&mut slots, name, c as i64, &c.to_string(), 4);
            }
            for (code, s) in [(11, "ff"), (12, "fi"), (13, "fl"), (14, "ffi"), (15, "ffl")] {
                assign(&mut slots, name, code, s, 4);
            }
        }
    }
    // Every simple Unicode symbol comes from the pinned command table and
    // the profile's recorded mathchar or one-glyph template. Aliased symbols
    // leave the same slot mapping; conflicting claims are marked ambiguous.
    for cmd in commands::all() {
        let symbol = match cmd.what {
            What::Symbol(s) | What::Character(s) => s,
            _ => continue,
        };
        let Some(ch) = symbol.char else {
            continue;
        };
        if ch.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&ch) || cmd.piece {
            continue;
        }
        let value = canon(ch);
        for name in std::iter::once(symbol.recorded.unwrap_or(cmd.names[0]))
            .chain(cmd.names.iter().copied())
        {
            let key = if matches!(cmd.what, What::Character(_)) || name.starts_with('\\') {
                name.to_string()
            } else {
                format!("\\{name}")
            };
            if let Some(m) = profile.meanings.commands.get(&key) {
                if let Some(code) = m
                    .strip_prefix("\\mathchar\"")
                    .and_then(|hex| i64::from_str_radix(hex, 16).ok())
                {
                    put_code(&mut slots, profile, code, &value, 3);
                }
                if let Some(code) = m
                    .strip_prefix("\\delimiter\"")
                    .and_then(|hex| i64::from_str_radix(hex.trim(), 16).ok())
                {
                    delimiters(&mut slots, profile, code, &value, 3);
                }
            }
            if let Some((family, code)) = direct_template(profile, &key) {
                put_family(&mut slots, profile, family, code, &value, 3);
            }
        }
    }
    // Structures whose rendered nucleus is a single known large operator.
    // The recorded template verifies whether the selected profile really
    // uses one glyph; e.g. Computer Modern iint composes two integral signs
    // and is therefore not mapped to U+222C as if either sign meant that.
    for (name, source) in [
        (r"\sum", "\u{2211}"),
        (r"\prod", "\u{220f}"),
        (r"\coprod", "\u{2210}"),
        (r"\int", "\u{222b}"),
        (r"\iint", "\u{222c}"),
        (r"\iiint", "\u{222d}"),
        (r"\oint", "\u{222e}"),
        (r"\oiint", "\u{222f}"),
        (r"\oiiint", "\u{2230}"),
        (r"\bigcap", "\u{22c2}"),
        (r"\bigcup", "\u{22c3}"),
        (r"\bigsqcup", "\u{2a06}"),
        (r"\bigvee", "\u{22c1}"),
        (r"\bigwedge", "\u{22c0}"),
        (r"\bigoplus", "\u{2a01}"),
        (r"\bigotimes", "\u{2a02}"),
        (r"\bigodot", "\u{2a00}"),
        (r"\biguplus", "\u{2a04}"),
        (r"\neq", "\u{2260}"),
        (r"\ne", "\u{2260}"),
    ] {
        if let Some((family, code)) = direct_template(profile, name) {
            put_family(&mut slots, profile, family, code, source, 4);
        }
    }
    // The pinned adapter uses family 2/3 slot 0x70 for \sqrtsign
    // (layout/math_ops.rs::radical_delimiter), and its TFM next-larger chain.
    put_family(&mut slots, profile, 2, 0x70, "\u{221a}", 4);
    put_family(&mut slots, profile, 3, 0x70, "\u{221a}", 4);
    // \not overlays the known slash glyph on the argument; preserve that
    // mark as a combining solidus instead of pretending the composite is
    // its underlying un-negated relation.
    if let Some(n) = profile
        .onearg
        .get(r"\not")
        .and_then(|t| t.mathlist.first())
        .map(|n| &n["nucleus"])
    {
        if n["kind"] == "char" {
            if let (Some(family), Some(code)) = (n["fam"].as_i64(), n["code"].as_i64()) {
                put_family(&mut slots, profile, family, code, "\u{338}", 4);
            }
        }
    }
    for (name, source) in [
        (r"\vec", "\u{20d7}"),
        (r"\hat", "\u{302}"),
        (r"\widehat", "\u{302}"),
        (r"\bar", "\u{304}"),
        (r"\tilde", "\u{303}"),
        (r"\widetilde", "\u{303}"),
        (r"\dot", "\u{307}"),
        (r"\ddot", "\u{308}"),
    ] {
        if let Some(atom) = profile.onearg.get(name).and_then(|t| t.mathlist.first()) {
            if atom["type"] == "accent" {
                if let (Some(family), Some(code)) = (atom["fam"].as_i64(), atom["code"].as_i64()) {
                    put_family(&mut slots, profile, family, code, source, 3);
                }
            }
        }
    }
    // TeX math alphabets use the same Latin letter codes in a family selected
    // by the profile. Preserve semantic script, fraktur and double-struck
    // variants, not just the similarly-shaped base letter.
    for (role, variant, lower) in [
        ("cal", "script", false),
        ("frak", "fraktur", true),
        ("bb", "double-struck", false),
    ] {
        if let Some(&family) = profile.profile.roles.get(role) {
            for c in ('A'..='Z').chain(('a'..='z').filter(|_| lower)) {
                if let Some(value) = typeset::parse::unicode::math_variant_to_unicode(
                    &c.to_string(),
                    Some(variant),
                    None,
                ) {
                    put_family(&mut slots, profile, family, c as i64, &value, 5);
                }
            }
        }
    }
    slots
}

fn slots(font: MathFont) -> &'static Slots {
    static CM: OnceLock<Slots> = OnceLock::new();
    static NTX: OnceLock<Slots> = OnceLock::new();
    match font {
        MathFont::ComputerModern => CM.get_or_init(|| build_slots(data::cm())),
        MathFont::Times => NTX.get_or_init(|| build_slots(data::ntx())),
    }
}

// Font source provenance is the pinned typeset glyph manifest (its
// data/glyphs/LICENSES.md and data/profiles/ntx/glyphs/LICENSES.md).
// Embed only audited families. A new, non-reserved derivative subset name
// and appropriate original licensing notice are stored in each CFF program.
// Fonts with uncertain rights, unlabelled custom paths, and ambiguous
// glyphs retain the existing vector drawing, not replacement text.
fn license(font: &str) -> Option<&'static str> {
    let match_prefix_digits = |prefix: &str| {
        font.strip_prefix(prefix)
            .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|c| c.is_ascii_digit()))
    };
    if [
        "cmr", "cmmi", "cmsy", "cmex", "cmbx", "cmti", "cmss", "cmtt", "cmmib", "cmbsy", "msam",
        "msbm", "eufm", "eurm",
    ]
    .iter()
    .any(|p| match_prefix_digits(p))
    {
        Some("Copyright (c) 1997, 2009 American Mathematical Society. Derived from the AMS Type 1 Computer Modern and AMS symbol font outlines, SIL Open Font License 1.1 (https://openfontlicense.org). GraphType PDF subset; original Reserved Font Names not used.")
    } else if matches!(
        font,
        "ntx-Bold-tlf-ot1"
            | "ntx-BoldItalic-tlf-ot1"
            | "ntx-BoldItalic-tlf-sc-ot1"
            | "ntx-Italic-tlf-ot1"
            | "ntx-Italic-tlf-sc-ot1"
            | "ntx-Regular-tlf-ot1"
            | "ntxth-Italic-tlf-ot1"
            | "rm-qhvb"
            | "rm-qhvbi-sc"
            | "rm-qhvbi"
            | "rm-qhvr"
            | "rm-qhvri-sc"
            | "rm-qhvri"
    ) {
        Some("Copyright 2006-2009 B. Jackowski and J.M. Nowacki (TeX Gyre); newtx modifications Copyright (c) 2015-2023 Michael Sharpe. Derived from newtx virtual font outlines under GUST Font License / LPPL 1.3c (https://tug.org/fonts/licenses/GUST-FONT-LICENSE.txt). Source: https://ctan.org/pkg/newtx. GraphType PDF subset.")
    } else if matches!(
        font,
        "ntxbexa"
            | "ntxbexx"
            | "ntxbmi"
            | "ntxbmi5"
            | "ntxbmi7"
            | "ntxbmia"
            | "ntxbsy"
            | "ntxbsy5"
            | "ntxbsy7"
            | "ntxbsyc"
            | "ntxbsym"
            | "ntxexa"
            | "ntxexx"
            | "ntxmi"
            | "ntxmi5"
            | "ntxmi7"
            | "ntxmia"
            | "ntxsy"
            | "ntxsy5"
            | "ntxsy7"
            | "ntxsyc"
            | "ntxsym"
            | "txbtt"
            | "txbttsc"
            | "txbttsl"
            | "txtt"
            | "txttsc"
            | "txttsl"
    ) {
        Some("Derived from txfonts and GNU FreeFont; Copyright Young Ryu; modifications Copyright (c) Michael Sharpe. GNU General Public License; newtx package: LaTeX Project Public License. Corresponding Type 1 source: https://ctan.org/pkg/newtx and https://ctan.org/pkg/txfonts. GraphType PDF subset.")
    } else {
        None
    }
}

struct MathGlyph {
    font: String,
    source: String,
    upem: f64,
    width: f64,
    license: &'static str,
}

fn metadata(id: OutlineId, font: MathFont) -> Option<MathGlyph> {
    let source = outline_source(id);
    if !source.from_table {
        return None;
    }
    let face = &source.font;
    let license = license(face)?;
    let (_, unicode) = slots(font).get(&(face.clone(), source.code))?;
    let unicode = unicode.clone()?;
    let (data, times) = match font {
        MathFont::ComputerModern => (data::cm(), false),
        MathFont::Times => (data::ntx(), true),
    };
    let tfm = data.tfm.get(face)?;
    let info = tfm.chars.get(&source.code.to_string())?;
    let width = *tfm.widths.get(usize::try_from(info[0]).ok()?)? as f64 / 1048576. * 1000.;
    let table = data::glyph_table(times, face)?;
    // Make provenance and outline scaling match the *actual* source table.
    if table.glyphs.get(&source.code.to_string())?.d() != source.d {
        return None;
    }
    if table.units_per_em <= 0.
        || !table.units_per_em.is_finite()
        || width < 0.
        || !width.is_finite()
    {
        return None;
    }
    Some(MathGlyph {
        font: face.clone(),
        source: unicode,
        upem: table.units_per_em,
        width,
        license,
    })
}

struct GlyphEntry {
    source: String,
    program: CharString,
}

struct Subset {
    name: String,
    notice: String,
    glyphs: Vec<GlyphEntry>,
    lookup: BTreeMap<u32, u16>,
}

impl Subset {
    fn new(index: usize, font: &MathGlyph) -> Self {
        // Distinct namespace from TTF text subset tags. All six chars uppercase.
        let mut tag = *b"MAAAAA";
        let mut n = index;
        for c in tag[1..].iter_mut().rev() {
            *c += (n % 26) as u8;
            n /= 26;
        }
        let tag = std::str::from_utf8(&tag).expect("ASCII");
        Self {
            name: format!("{tag}+GraphTypeMath-{}", index + 1),
            notice: format!("Source TFM: {}. {}", font.font, font.license),
            glyphs: Vec::new(),
            lookup: BTreeMap::new(),
        }
    }

    fn include(&mut self, id: OutlineId, meta: &MathGlyph, path: &Path) -> Result<u16, String> {
        if let Some(&cid) = self.lookup.get(&id.0) {
            return Ok(cid);
        }
        let cid = u16::try_from(self.glyphs.len() + 1)
            .map_err(|_| msg::vector_dimensions().to_string())?;
        if cid == u16::MAX {
            return Err(msg::vector_dimensions().into());
        }
        let program = CharString::new(&path.d, meta.upem, meta.width)?;
        self.glyphs.push(GlyphEntry {
            source: meta.source.clone(),
            program,
        });
        self.lookup.insert(id.0, cid);
        Ok(cid)
    }
    fn bbox(&self) -> Rect {
        self.glyphs
            .iter()
            .map(|g| g.program.bbox)
            .reduce(|a, b| a.union(b))
            .unwrap_or(Rect::ZERO)
    }
    fn widths(&self) -> String {
        let mut result = String::from("[1 [");
        for g in &self.glyphs {
            write!(result, "{:.6} ", g.program.width).unwrap();
        }
        result.push_str("]]");
        result
    }
    fn cmap(&self) -> String {
        let mut s = format!("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /{}-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n", self.name);
        for (i, chunk) in self.glyphs.chunks(100).enumerate() {
            writeln!(s, "{} beginbfchar", chunk.len()).unwrap();
            for (j, g) in chunk.iter().enumerate() {
                write!(s, "<{:04X}> <", 1 + i * 100 + j).unwrap();
                for u in g.source.encode_utf16() {
                    write!(s, "{u:04X}").unwrap();
                }
                s.push_str(">\n");
            }
            s.push_str("endbfchar\n");
        }
        s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        s
    }
}

#[derive(Default)]
pub(super) struct MathFonts {
    faces: BTreeMap<String, usize>,
    subsets: Vec<Subset>,
}

impl MathFonts {
    /// In the Computer Modern profile, \neq is a zero-advance \not glyph
    /// followed at exactly the same baseline by the equal sign. This
    /// verified pair denotes U+2260; its component glyphs must nevertheless
    /// remain the same visible native text as other mathematical signs.
    pub fn composed_neq(left: &Path, right: &Path, profile: MathFont) -> bool {
        if profile != MathFont::ComputerModern
            || left.origin != right.origin
            || left.scale != right.scale
            || left.scale.0 <= 0.
            || left.scale.1 != -left.scale.0
        {
            return false;
        }
        let (Some(Glyph::Math(a)), Some(Glyph::Math(b))) = (left.glyph, right.glyph) else {
            return false;
        };
        let (Some(a), Some(b)) = (metadata(a, profile), metadata(b, profile)) else {
            return false;
        };
        a.source == "\u{338}" && a.width == 0. && b.source == "="
    }

    /// true if the mapped glyph was painted as real native text (or was
    /// positively outside the publication crop). false keeps its exact path.
    pub fn write(
        &mut self,
        out: &mut String,
        path: &Path,
        origin: Affine,
        sheet: Sheet,
        color: Color,
        profile: MathFont,
    ) -> Result<bool, String> {
        let Some(Glyph::Math(id)) = path.glyph else {
            return Ok(false);
        };
        let Some(meta) = metadata(id, profile) else {
            return Ok(false);
        };
        if path.scale.0 <= 0. || path.scale.1 != -path.scale.0 {
            return Ok(false);
        }
        let transform = origin * Affine::translate(path.origin);
        let bez = crate::vector::outline(
            &path.d,
            transform * Affine::scale_non_uniform(path.scale.0, path.scale.1),
        );
        if !bez.is_finite() {
            return Err(msg::vector_dimensions().into());
        }
        let bounds = bez.bounding_box();
        let [l, t, r, b] = sheet.bounds;
        if bounds.x1 < l || bounds.x0 > r || bounds.y1 < t || bounds.y0 > b {
            return Ok(true);
        }
        let index = if let Some(&i) = self.faces.get(&meta.font) {
            i
        } else {
            let i = self.subsets.len();
            self.subsets.push(Subset::new(i, &meta));
            self.faces.insert(meta.font.clone(), i);
            i
        };
        let cid = self.subsets[index].include(id, &meta, path)?;
        let [a, b, c, d, x, y] = transform.as_coeffs();
        let (x, y) = sheet.project((x, y));
        let size = path.scale.0 * meta.upem * sheet.scale;
        if ![a, b, c, d, x, y, size].iter().all(|x| x.is_finite()) || size <= 0. {
            return Err(msg::vector_dimensions().into());
        }
        super::rgb(out, color, "rg");
        // The PDF font matrix is 1/1000; text's y is reversed into the
        // page-space transform, preserving the canvas's y-down convention.
        writeln!(out, "BT /M{index} {size:.8} Tf {a:.10} {b:.10} {:.10} {:.10} {x:.8} {y:.8} Tm <{cid:04X}> Tj ET", -c, -d).unwrap();
        Ok(true)
    }

    pub fn objects(&self, start: usize) -> Result<(String, Vec<String>), String> {
        let mut objects = Vec::new();
        let mut resources = String::new();
        for (i, font) in self.subsets.iter().enumerate() {
            let id = start + objects.len();
            let name = &font.name;
            let bbox = font.bbox();
            let [l, b, r, t] = [
                bbox.x0.floor(),
                bbox.y0.floor(),
                bbox.x1.ceil(),
                bbox.y1.ceil(),
            ];
            let ascent = t.max(750.);
            let descent = b.min(-250.);
            objects.push(format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>", id+1,id+4));
            objects.push(format!("<< /Type /Font /Subtype /CIDFontType0 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW 1000 /W {} >>",id+2,font.widths()));
            objects.push(format!("<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [{l} {b} {r} {t}] /ItalicAngle 0 /Ascent {ascent} /Descent {descent} /CapHeight 700 /StemV 80 /FontFile3 {} 0 R >>",id+3));
            let glyphs: Vec<_> = font.glyphs.iter().map(|g| g.program.clone()).collect();
            let bytes = cff::compile(name, &font.notice, &glyphs, bbox)?;
            let mut hex = String::with_capacity(bytes.len() * 2 + 2);
            for byte in bytes {
                write!(hex, "{byte:02X}").unwrap();
            }
            hex.push_str(">\n");
            objects.push(super::stream(
                "/Subtype /CIDFontType0C /Filter /ASCIIHexDecode ",
                &hex,
            ));
            objects.push(super::stream("", &font.cmap()));
            write!(resources, "/M{i} {id} 0 R ").unwrap();
        }
        Ok((resources, objects))
    }
}
