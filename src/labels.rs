//! One positioned drawing per distinct label. The screen and publication writers
//! share the same outlines, independently of the label's color and placement.
use crate::text::{Block, Fragment};
use crate::{messages as msg, Kind, MathFont, Point};
use serde::Serialize;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{Arc, OnceLock},
};
use typeset::{
    fonts::{FaceId, Fonts, Run},
    render::{layout_with_fonts, ChineseFont, EngineSvgOptions, LetterFont},
    view::{outline_commands, Item, OutlineId, PathCommand as Cmd},
};

pub(crate) fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        // A drawing must resolve to the same faces even on a headless host.
        let mut db = fontdb::Database::new();
        let data: &'static [u8] = include_bytes!("../resources/fonts/NotoSansSC-VF.ttf");
        db.load_font_source(fontdb::Source::Binary(Arc::new(data)));
        Fonts::new(db)
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Glyph {
    Math(OutlineId),
    Native(FaceId, u16, u32),
}

pub(crate) struct Path {
    pub glyph: Option<Glyph>,
    pub d: Arc<[Cmd]>,
    pub origin: Point,
    pub scale: Point,
}

pub(crate) struct Text {
    pub source: String,
    pub origin: Point,
    pub size: f64,
    pub run: Arc<Run>,
}

pub(crate) struct Piece {
    pub paths: Vec<Path>,
    pub text: Option<Text>,
    pub color: Option<String>,
}

impl Piece {
    fn native(
        source: String,
        origin: Point,
        size: f64,
        run: Arc<Run>,
        color: Option<String>,
    ) -> Self {
        let paths = run
            .glyphs
            .iter()
            .filter(|g| !g.commands.is_empty())
            .map(|g| Path {
                glyph: Some(Glyph::Native(g.face, g.weight, g.id)),
                d: g.commands.clone(),
                origin: (origin.0 + size * g.x, origin.1 + size * g.y),
                scale: (size * g.scale, -size * g.scale),
            })
            .collect();
        Self {
            paths,
            text: Some(Text {
                source,
                origin,
                size,
                run,
            }),
            color,
        }
    }

    fn math(item: Item) -> Result<Self, String> {
        use Cmd::{Close, Line, Move};
        let (path, color) = match item {
            Item::Glyph {
                outline,
                x,
                y,
                scale,
                color,
            } => (
                Path {
                    glyph: Some(Glyph::Math(outline)),
                    d: outline_commands(outline)?,
                    origin: (x, y),
                    scale: (scale, -scale),
                },
                color,
            ),
            Item::Rule {
                x,
                y,
                width,
                height,
                color,
            } => (
                Path {
                    glyph: None,
                    origin: (x, y),
                    scale: (1., 1.),
                    d: Arc::from([
                        Move(0., 0.),
                        Line(width, 0.),
                        Line(width, height),
                        Line(0., height),
                        Close,
                    ]),
                },
                color,
            ),
            Item::Oval {
                cx,
                cy,
                rx,
                ry,
                stroke,
                color,
            } => (
                Path {
                    glyph: None,
                    origin: (cx, cy),
                    scale: (1., 1.),
                    d: ring(rx, ry, stroke),
                },
                (!color.is_empty()).then_some(color),
            ),
            Item::Text {
                text,
                x,
                y,
                size,
                run,
                color,
                ..
            } => {
                return Ok(Self::native(
                    text,
                    (x, y),
                    size,
                    run.expect("layout_with_fonts shapes all native text"),
                    color,
                ))
            }
        };
        Ok(Self {
            paths: vec![path],
            text: None,
            color,
        })
    }
}

// The oval over a contour integral is stroked. Wind the inner ellipse backwards.
fn ring(rx: f64, ry: f64, stroke: f64) -> Arc<[Cmd]> {
    use Cmd::{Close, Cubic, Move};
    let ellipse = |a: f64, b: f64| {
        let k = 4. / 3. * (2_f64.sqrt() - 1.);
        [
            Move(a, 0.),
            Cubic(a, k * b, k * a, b, 0., b),
            Cubic(-k * a, b, -a, k * b, -a, 0.),
            Cubic(-a, -k * b, -k * a, -b, 0., -b),
            Cubic(k * a, -b, a, -k * b, a, 0.),
            Close,
        ]
    };
    let h = stroke / 2.;
    let mut d = ellipse(rx + h, ry + h).to_vec();
    if rx > h && ry > h {
        d.extend(ellipse(rx - h, h - ry));
    }
    d.into()
}

pub(crate) struct Layout {
    pub source: String,
    pub size: f64,
    pub math: bool,
    pub math_font: MathFont,
    pub display: bool,
    pub pieces: Vec<Piece>,
    pub left: f64,
    pub right: f64,
    pub ascent: f64,
    pub descent: f64,
    pub advance: f64,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Mode {
    Plain,
    Inline,
    Display,
}

impl Layout {
    fn new(source: &str, size: f64, mode: Mode, font: MathFont) -> Result<Self, String> {
        let display = mode == Mode::Display;
        if mode == Mode::Plain {
            let family = ChineseFont::NotoSans.family(cfg!(target_os = "macos"));
            let run = fonts().shape(family, source, "")?;
            let m = run.metrics;
            return Ok(Self {
                source: source.into(),
                size,
                math: false,
                math_font: font,
                display,
                left: m.left * size,
                right: (m.width + m.italic) * size,
                ascent: m.ascent * size,
                descent: m.descent * size,
                advance: m.width * size,
                pieces: vec![Piece::native(
                    source.into(),
                    (0., 0.),
                    size,
                    Arc::new(run),
                    None,
                )],
            });
        }
        let opts = EngineSvgOptions {
            font_size_px: size,
            display_mode: display,
            chinese: ChineseFont::NotoSans,
            letter: match font {
                MathFont::ComputerModern => LetterFont::Katex,
                MathFont::Times => LetterFont::Times,
            },
            // An unstyled integral oval inherits the label ink at paint time.
            color: String::new(),
            ..Default::default()
        };
        let view = layout_with_fonts(source, &opts, fonts()).map_err(msg::formula_layout)?;
        let mut pieces = view
            .items
            .into_iter()
            .map(Piece::math)
            .collect::<Result<Vec<_>, _>>()?;
        // All destinations must accept the color before the transaction is committed.
        for color in pieces.iter_mut().filter_map(|piece| piece.color.as_mut()) {
            let rgb = opaque_color(color)?;
            *color = format!("#{:02x}{:02x}{:02x}", rgb.red, rgb.green, rgb.blue);
        }
        if pieces.iter().all(|p| p.paths.is_empty()) {
            return Err(msg::empty_formula().into());
        }
        Ok(Self {
            source: source.into(),
            size,
            math: true,
            math_font: font,
            display,
            left: view.left,
            right: view.right,
            ascent: view.ascent,
            descent: view.descent,
            advance: view.advance,
            pieces,
        })
    }
}

pub(crate) fn opaque_color(color: &str) -> Result<svgtypes::Color, String> {
    color
        .parse::<svgtypes::Color>()
        .ok()
        .filter(|c| c.alpha == 255)
        .ok_or_else(|| msg::invalid_ink(color))
}

// A worker uses one immutable font catalog. Keep the current and previous generation,
// so a cold scan cannot grow memory indefinitely or evict every hot tick at once.
type Key = (String, u64, Mode, MathFont);
#[derive(Default)]
struct Cache {
    current: HashMap<Key, Arc<Layout>>,
    previous: HashMap<Key, Arc<Layout>>,
    weight: usize,
}
thread_local! { static CACHE: RefCell<Cache> = RefCell::default(); }

fn cached(source: &str, size: f64, mode: Mode, font: MathFont) -> Result<Arc<Layout>, String> {
    // Native text is unchanged by the mathematical profile.
    let font = if mode == Mode::Plain {
        MathFont::default()
    } else {
        font
    };
    let key = (source.to_owned(), size.to_bits(), mode, font);
    CACHE.with_borrow_mut(|cache| {
        if let Some(hit) = cache.current.get(&key) {
            return Ok(hit.clone());
        }
        let layout = match cache.previous.remove(&key) {
            Some(hit) => hit,
            None => Arc::new(Layout::new(source, size, mode, font)?),
        };
        // Count drawing records as well as strings. The font catalog owns shared outlines.
        let cost = source.len() * 3
            + layout
                .pieces
                .iter()
                .map(|piece| 1 + piece.paths.len())
                .sum::<usize>()
                * 160;
        if cache.current.len() >= 1024 || cache.weight + cost > 4 * 1024 * 1024 {
            cache.previous = std::mem::take(&mut cache.current);
            cache.weight = 0;
        }
        cache.weight += cost;
        cache.current.insert(key, layout.clone());
        Ok(layout)
    })
}

pub(crate) fn measure(
    text: &str,
    size: f64,
    math: bool,
    font: MathFont,
) -> Result<Arc<Layout>, String> {
    cached(
        text,
        size,
        if math { Mode::Inline } else { Mode::Plain },
        font,
    )
}

#[derive(Clone, PartialEq)]
pub(crate) enum Content {
    Formula(String, f64),
    Plain(String, f64),
    Block(Block),
}

impl Content {
    pub fn of(scene: &crate::Scene, decl: &crate::Declaration, size: f64) -> Result<Self, String> {
        Ok(match &decl.kind {
            Kind::Measure(_) => Self::Plain(
                scene.measurement_text(decl).expect("defined measurement"),
                size,
            ),
            Kind::Formula { latex, .. } => Self::Formula(latex.clone(), size),
            Kind::CurveLabel { inputs: [_, curve] } => {
                let definition = scene
                    .decls
                    .iter()
                    .find(|d| d.name == *curve)
                    .and_then(|d| d.kind.curve_latex(curve))
                    .expect("validated curve label reference");
                crate::syntax::validate_formula(&definition)?;
                Self::Formula(definition, size)
            }
            Kind::Text { block, .. } => {
                let mut block = block.clone();
                block.size = size;
                Self::Block(block)
            }
            _ => Self::Formula(decl.name.replace('_', r"\_"), size),
        })
    }
}

pub(crate) struct Label {
    pub content: Content,
    pub rotation: f64,
    pub parts: Vec<Fragment>,
    pub color: String,
}

impl Label {
    pub fn new(content: Content, color: String, font: MathFont) -> Result<Self, String> {
        let (parts, rotation) = match &content {
            Content::Formula(latex, size) => (
                vec![(cached(latex, *size, Mode::Display, font)?, 0., 0.)],
                0.,
            ),
            Content::Plain(text, size) => {
                (vec![(cached(text, *size, Mode::Plain, font)?, 0., 0.)], 0.)
            }
            Content::Block(block) => (block.layout(font)?, block.rotation),
        };
        if !parts
            .iter()
            .any(|(l, _, _)| l.pieces.iter().any(|p| !p.paths.is_empty()))
        {
            return Err(msg::empty_formula().into());
        }
        Ok(Self {
            content,
            parts,
            rotation,
            color,
        })
    }

    pub fn bounds(&self) -> [f64; 4] {
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for (l, x, y) in &self.parts {
            for a in [x - l.left, x + l.right] {
                for h in [y - l.ascent, y + l.descent] {
                    let (u, v) = (a * cos - h * sin, a * sin + h * cos);
                    b = [b[0].min(u), b[1].min(v), b[2].max(u), b[3].max(v)];
                }
            }
        }
        b
    }
}

#[derive(Serialize)]
struct WirePath<'a> {
    d: Vec<f64>,
    fill: &'a str,
}

impl Serialize for Label {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let mut paths = Vec::new();
        for (l, x, y) in &self.parts {
            for piece in &l.pieces {
                let fill = piece.color.as_deref().unwrap_or(&self.color);
                for p in &piece.paths {
                    let mut d = Vec::with_capacity(4 * p.d.len());
                    let point = |a: f64, b: f64| {
                        let u = x + p.origin.0 + a * p.scale.0;
                        let v = y + p.origin.1 + b * p.scale.1;
                        [u * cos - v * sin, u * sin + v * cos]
                    };
                    for cmd in p.d.iter() {
                        match *cmd {
                            Cmd::Move(a, b) => {
                                d.push(0.);
                                d.extend(point(a, b));
                            }
                            Cmd::Line(a, b) => {
                                d.push(1.);
                                d.extend(point(a, b));
                            }
                            Cmd::Quad(a, b, c, e) => {
                                d.push(2.);
                                d.extend(point(a, b));
                                d.extend(point(c, e));
                            }
                            Cmd::Cubic(a, b, c, e, f, g) => {
                                d.push(3.);
                                d.extend(point(a, b));
                                d.extend(point(c, e));
                                d.extend(point(f, g));
                            }
                            Cmd::Close => d.push(4.),
                        }
                    }
                    paths.push(WirePath { d, fill });
                }
            }
        }
        let mut out = s.serialize_struct("Label", 1)?;
        out.serialize_field("paths", &paths)?;
        out.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integral_oval_inherits_the_same_ink_as_its_strokes() {
        let label = Label::new(
            Content::Formula(r"\oiiint".into(), 32.),
            "#252d41".into(),
            MathFont::default(),
        )
        .unwrap();
        let painted = serde_json::to_value(&label).unwrap();
        let paths = painted["paths"].as_array().unwrap();
        assert_eq!(paths.len(), 4);
        assert!(paths.iter().all(|path| path["fill"] == "#252d41"));
    }

    #[test]
    fn reuse_only_equal_layouts() {
        let a = measure("10", 24., true, MathFont::default()).unwrap();
        assert!(Arc::ptr_eq(
            &a,
            &measure("10", 24., true, MathFont::default()).unwrap()
        ));
        assert!(!Arc::ptr_eq(
            &a,
            &measure("10", 20., true, MathFont::default()).unwrap()
        ));
        assert!(!Arc::ptr_eq(
            &a,
            &cached("10", 24., Mode::Display, MathFont::default()).unwrap()
        ));
    }
}
