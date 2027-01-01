//! Text annotations in paper coordinates. A formula is an indivisible inline object.
use crate::labels::{measure, Layout};
use crate::{messages as msg, syntax::validate_formula, MathFont};
use std::{collections::BTreeMap, sync::Arc};
use unicode_linebreak::{linebreaks, BreakOpportunity};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    content: Arc<Content>,
    pub width: Option<f64>,
    pub align: Align,
    /// Clockwise degrees in the page's downward y coordinate system.
    pub rotation: f64,
    pub size: f64,
    pub leading: f64,
}

// Use Unicode object replacements so break decisions on either side of a formula
// still see adjacent punctuation, nonbreaking spaces and other inline objects.
const OBJECT: char = '\u{fffc}';

#[derive(Debug, PartialEq, Default)]
struct Content {
    text: String,
    math: BTreeMap<usize, String>,
}

impl Content {
    fn parse(source: &str) -> Result<Self, String> {
        let mut content = Self::default();
        let mut start = None;
        let mut chars = source.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            match (start, c) {
                (None, '$') => start = Some(i + 1),
                (None, '\\') if chars.next_if(|&(_, c)| c == '$').is_some() => {
                    content.text.push('$')
                }
                (None, c) => content.text.push(c),
                (Some(begin), '$') => {
                    let latex = &source[begin..i];
                    validate_formula(latex)?;
                    content.math.insert(content.text.len(), latex.to_owned());
                    content.text.push(OBJECT);
                    start = None;
                }
                (Some(_), '\\') => {
                    chars.next();
                }
                (Some(_), _) => {}
            }
        }
        if start.is_some() {
            return Err(msg::inline_math().into());
        }
        Ok(content)
    }
}

pub(crate) type Fragment = (Arc<Layout>, f64, f64);

#[derive(Default)]
struct Line {
    parts: Vec<Fragment>,
    advance: f64,
    ascent: f64,
    descent: f64,
}

impl Line {
    fn append(&mut self, text: &str, size: f64, math: bool, font: MathFont) -> Result<(), String> {
        if text.is_empty() {
            return Ok(());
        }
        let layout = measure(text, size, math, font)?;
        let x = self.advance;
        self.advance += layout.advance;
        self.ascent = self.ascent.max(layout.ascent);
        self.descent = self.descent.max(layout.descent);
        self.parts.push((layout, x, 0.0));
        Ok(())
    }
}

impl Block {
    pub(crate) fn parse<'a>(
        literal: &str,
        mut options: impl Iterator<Item = &'a str>,
    ) -> Result<Self, String> {
        let text: String = serde_json::from_str(literal).map_err(|_| msg::text_string())?;
        if text.trim().is_empty()
            || text.len() > 4096
            || text.chars().any(|c| c.is_control() && c != '\n')
        {
            return Err(msg::text_string().into());
        }
        let number = |token: &str, min: f64, max: f64| {
            token
                .parse::<f64>()
                .ok()
                .filter(|v| (min..=max).contains(v))
                .ok_or_else(msg::text_options)
        };
        let width = match options.next() {
            None | Some("auto") => None,
            Some(w) => Some(number(w, 1., 10_000.)?),
        };
        let align = match options.next() {
            None | Some("left") => Align::Left,
            Some("center") => Align::Center,
            Some("right") => Align::Right,
            _ => return Err(msg::text_options().into()),
        };
        let rotation = number(options.next().unwrap_or("0"), f64::MIN, f64::MAX)? % 360.;
        let size = number(options.next().unwrap_or("24"), 1., 512.)?;
        let leading = number(options.next().unwrap_or("1.2"), 0.5, 10.)?;
        if options.next().is_some() {
            return Err(msg::text_options().into());
        }
        Ok(Self {
            content: Arc::new(Content::parse(&text)?),
            width,
            align,
            rotation,
            size,
            leading,
        })
    }

    fn line(&self, mut start: usize, end: usize, font: MathFont) -> Result<Line, String> {
        let mut line = Line::default();
        let text = &self.content.text;
        for (&offset, latex) in self.content.math.range(start..end) {
            line.append(&text[start..offset], self.size, false, font)?;
            line.append(latex, self.size, true, font)?;
            start = offset + OBJECT.len_utf8();
        }
        line.append(text[start..end].trim_end(), self.size, false, font)?;
        Ok(line)
    }

    // Search short prefixes first, then bisect. Each candidate is shaped as a
    // whole line so wrapping preserves kerning, ligatures and word boundaries.
    fn fit(
        &self,
        start: usize,
        ends: &[usize],
        width: f64,
        font: MathFont,
    ) -> Result<(usize, Line), String> {
        let (mut count, mut limit) = (0, ends.len() + 1);
        let mut candidate = 1;
        let mut best = None;
        while count + 1 < limit {
            let line = self.line(start, ends[candidate - 1], font)?;
            if line.advance <= width {
                count = candidate;
                best = Some(line);
            } else {
                limit = candidate;
            }
            candidate = if limit > ends.len() {
                (count * 2).min(ends.len())
            } else {
                (count + limit) / 2
            };
        }
        best.map(|line| (count, line))
            .ok_or_else(|| msg::text_overflow(width))
    }

    pub(crate) fn layout(&self, font: MathFont) -> Result<Vec<Fragment>, String> {
        let text = &self.content.text;
        let mut lines = Vec::new();
        let mut ends = Vec::new();
        let mut start = 0;
        let mut graphemes = text.grapheme_indices(true).peekable();
        for (end, kind) in linebreaks(text) {
            if kind == BreakOpportunity::Allowed {
                if self.width.is_some() {
                    while graphemes.next_if(|&(i, _)| i < end).is_some() {}
                    if graphemes.peek().is_some_and(|&(i, _)| i == end) {
                        ends.push(end);
                    }
                }
                continue;
            }
            if let Some(width) = self.width {
                ends.push(end);
                let mut remaining = &ends[..];
                while !remaining.is_empty() {
                    let (count, line) = self.fit(start, remaining, width, font)?;
                    lines.push(line);
                    start = remaining[count - 1];
                    remaining = &remaining[count..];
                }
                ends.clear();
            } else {
                lines.push(self.line(start, end, font)?);
                start = end;
            }
        }

        let width = self
            .width
            .unwrap_or_else(|| lines.iter().map(|l| l.advance).fold(0., f64::max));
        let mut parts = Vec::new();
        let mut baseline = 0.;
        let mut previous_descent = 0.;
        for (i, line) in lines.into_iter().enumerate() {
            if i > 0 {
                baseline += (self.size * self.leading).max(previous_descent + line.ascent);
            }
            previous_descent = line.descent;
            let shift = match self.align {
                Align::Left => 0.,
                Align::Center => (width - line.advance) / 2.,
                Align::Right => width - line.advance,
            };
            parts.extend(
                line.parts
                    .into_iter()
                    .map(|(layout, x, _)| (layout, x + shift, baseline)),
            );
        }
        Ok(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaped_currency_and_inline_math_keep_their_offsets_after_unicode() {
        let content = Content::parse(r"价格 \$5, $x$ 与 $\frac{y}{2}$").unwrap();
        assert_eq!(content.text, format!("价格 $5, {OBJECT} 与 {OBJECT}"));
        let expected = ["x", r"\frac{y}{2}"];
        assert_eq!(content.math.len(), expected.len());
        for ((&offset, latex), expected) in content.math.iter().zip(expected) {
            assert!(content.text[offset..].starts_with(OBJECT));
            assert_eq!(latex, expected);
        }
    }

    #[test]
    fn aligned_lines_share_baselines_and_clear_tall_inline_formulas() {
        let block = Block::parse(
            r#""Value $x$ = $\\frac{a}{b}$\n$\\frac{c}{d}$""#,
            ["300", "right", "0", "24", "0.5"].into_iter(),
        )
        .unwrap();
        let parts = block.layout(MathFont::default()).unwrap();
        assert_eq!(parts.len(), 5);
        let top = &parts[..4];
        let (bottom, x, y) = &parts[4];
        for (layout, _, baseline) in top {
            assert_eq!(*baseline, 0.);
            assert!(*y >= layout.descent + bottom.ascent);
        }
        assert!((top[3].1 + top[3].0.advance - 300.).abs() < 1e-6);
        assert!((x + bottom.advance - 300.).abs() < 1e-6);
    }

    #[test]
    fn wrap_at_spaces_and_respect_blank_lines_and_nonbreaking_units() {
        let single = measure("time", 24., false, MathFont::default())
            .unwrap()
            .advance;
        let mut block =
            Block::parse(r#""time time\n\ntime""#, ["auto", "center"].into_iter()).unwrap();
        block.width = Some(single + 1.);
        let runs = block.layout(MathFont::default()).unwrap();
        assert_eq!(runs.len(), 3);
        assert!((runs[0].1 - 0.5).abs() < 1e-6);
        assert!(runs[0].2 < runs[1].2);
        assert!((runs[2].2 - runs[1].2 - 2. * block.size * block.leading).abs() < 1e-6);

        let mut units = Block::parse(r#""time\u00a0time""#, std::iter::empty()).unwrap();
        units.width = block.width;
        assert!(units.layout(MathFont::default()).is_err());
    }
}
