//! Editable TikZ. Page positions use 96 CSS pixels per inch, with y pointing down.
use crate::{messages as msg, paint::Paint, Point};
use std::{collections::BTreeSet, fmt::Write};
use typeset::commands::{lookup, Package, Structure, What};

use crate::publication::Sheet;

const BP: f64 = 72. / 96.;

fn number(value: f64) -> String {
    // Keep simple values readable and eliminate signed zero after a rotation.
    (0. + (value * 10_000.).round() / 10_000.).to_string()
}

fn color<'a>(colors: &mut BTreeSet<&'a str>, value: &'a str) -> String {
    match value.strip_prefix('#') {
        Some(hex) => {
            colors.insert(hex);
            format!("gt{hex}")
        }
        None => value.to_owned(), // White point outlines and unfilled circles.
    }
}

fn literal(source: &str) -> String {
    let mut out = String::new();
    for c in source.chars() {
        match c {
            '\\' => out.push_str(r"\textbackslash{}"),
            '~' => out.push_str(r"\textasciitilde{}"),
            '^' => out.push_str(r"\textasciicircum{}"),
            ' ' | '%' | '$' | '#' | '&' | '{' | '}' | '_' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

// A successful layout doesn't imply that a TeX installation should execute
// every command from a drawing. Keep editable math to known symbols and macros.
fn math_command(token: &str) -> bool {
    if lookup(token).is_some_and(|cmd| {
        // Commands such as \sin have both a package form and a LaTeX operator.
        (cmd.replaces == Some(Package::Latex)
            || matches!(
                cmd.package,
                Package::Latex | Package::Amsmath | Package::Amssymb | Package::Mathtools
            ))
            && cmd.forms().any(|(_, what)| {
                matches!(
                    what,
                    What::Symbol(_)
                        | What::Structure(
                            Structure::Operator { .. } | Structure::BigOperator { .. }
                        )
                )
            })
    }) {
        return true;
    }
    const COMMANDS: &str = "
        frac dfrac tfrac cfrac binom dbinom tbinom sqrt overline underline bar vec hat dot ddot
        dddot ddddot widehat widetilde tilde check acute grave breve mathring overbrace underbrace
        overrightarrow overleftarrow overleftrightarrow xleftarrow xrightarrow
        left right middle big Big bigg Bigg bigl bigr Bigl Bigr biggl biggr Biggl Biggr
        limits nolimits displaystyle textstyle scriptstyle scriptscriptstyle
        mathrm mathit mathsf mathbf mathtt mathcal mathbb mathfrak mathnormal boldsymbol
        text textrm textsf texttt textnormal textbf textit mbox operatorname mathop
        boxed phantom hphantom vphantom overset underset stackrel substack
        dots cdots ldots ddots vdots mod bmod pmod pod not quad qquad thinspace negthinspace";
    let name = &token[1..];
    COMMANDS.split_ascii_whitespace().any(|c| c == name)
        || (name.len() == 1 && r"\{}%$#&_.,!;: |>".contains(name))
}

fn math_source(source: &str) -> Result<String, String> {
    // TeX performs ^^ substitutions before tokenization.
    if source.contains("^^") {
        return Err(msg::tikz_formula("^^"));
    }
    let mut envs = Vec::new();
    let mut out = String::with_capacity(source.len());
    let mut pending = source;
    let mut rest = source;
    while let Some(c) = rest.chars().next() {
        let start = rest;
        rest = &rest[c.len_utf8()..];
        match c {
            '\\' => {
                let Some(next) = rest.chars().next() else {
                    return Err(msg::tikz_formula("\\"));
                };
                rest = if next.is_ascii_alphabetic() {
                    rest.trim_start_matches(|ch: char| ch.is_ascii_alphabetic())
                } else {
                    &rest[next.len_utf8()..]
                };
                let token = &start[..start.len() - rest.len()];
                if matches!(token, r"\begin" | r"\end") {
                    let (name, tail) = rest
                        .strip_prefix('{')
                        .and_then(|r| r.split_once('}'))
                        .ok_or_else(|| msg::tikz_formula(token))?;
                    if !matches!(
                        name,
                        "aligned"
                            | "gathered"
                            | "cases"
                            | "matrix"
                            | "pmatrix"
                            | "bmatrix"
                            | "Bmatrix"
                            | "vmatrix"
                            | "Vmatrix"
                            | "smallmatrix"
                    ) {
                        return Err(msg::tikz_formula(name));
                    }
                    if token == r"\begin" {
                        envs.push(name);
                    } else if envs.pop() != Some(name) {
                        return Err(msg::tikz_formula(token));
                    }
                    rest = tail;
                } else if matches!(token, r"\color" | r"\textcolor") {
                    // CSS color names accepted by the drawing may be unknown to xcolor.
                    let (ink, tail) = rest
                        .trim_start()
                        .strip_prefix('{')
                        .and_then(|r| r.split_once('}'))
                        .ok_or_else(|| msg::tikz_formula(token))?;
                    let rgb = crate::labels::opaque_color(ink)?;
                    out.push_str(&pending[..pending.len() - rest.len()]);
                    write!(
                        out,
                        "[HTML]{{{:02X}{:02X}{:02X}}}",
                        rgb.red, rgb.green, rgb.blue
                    )
                    .expect("write to string");
                    rest = tail;
                    pending = tail;
                } else if !math_command(token) {
                    return Err(msg::tikz_formula(token));
                }
            }
            '$' | '%' | '#' => return Err(msg::tikz_formula(c)),
            '&' if envs.is_empty() => return Err(msg::tikz_formula(c)),
            _ => {}
        }
    }
    if let Some(name) = envs.pop() {
        return Err(msg::tikz_formula(name));
    }
    out.push_str(pending);
    Ok(out)
}

// PGF parses dimensionless coordinates as TeX dimensions before scaling.
fn position(x: f64, y: f64) -> Result<String, String> {
    if !x.is_finite() || !y.is_finite() || x.abs().max(y.abs()) > 16_383. {
        return Err(msg::tikz_dimensions().into());
    }
    Ok(format!("({},{})", number(x), number(y)))
}

pub(crate) fn write<'a>(
    nodes: impl Iterator<Item = (&'a Paint, Point, &'a crate::Style)>,
    font: crate::MathFont,
) -> Result<String, String> {
    write_in(nodes, Sheet::default(), font)
}

pub(crate) fn write_in<'a>(
    nodes: impl Iterator<Item = (&'a Paint, Point, &'a crate::Style)>,
    sheet: Sheet,
    font: crate::MathFont,
) -> Result<String, String> {
    // Work in final, translated CSS coordinates rather than large off-page
    // workspace coordinates, including pen and text scaling.
    let position = |x, y| {
        let (x, y) = sheet.project((x, y));
        position(x, y)
    };
    let opposite = self::position(sheet.width, sheet.height)?;
    let bp = BP * sheet.scale;
    let mut body = String::new();
    let mut colors = BTreeSet::new();
    for (paint, (x, y), style) in nodes {
        if let Some(o) = style.opacity {
            writeln!(
                body,
                r"\begin{{scope}}[transparency group,opacity={}]",
                number(o)
            )
            .unwrap();
        }
        let (fill, stroke) = paint.component_alpha(style);
        let component = fill != 1. || stroke != 1.;
        if component {
            writeln!(
                body,
                r"\begin{{scope}}[fill opacity={},draw opacity={}]",
                number(fill),
                number(stroke)
            )
            .unwrap();
        }
        let mut dash = String::new();
        if let Some(d) = style.dash {
            for [on, off] in d.pattern(paint.width()).as_chunks::<2>().0 {
                if dash.is_empty() {
                    dash.push_str(",dash pattern=");
                }
                write!(dash, "on {}bp off {}bp ", number(on * bp), number(off * bp)).unwrap();
            }
        }
        match paint {
            Paint::Circle {
                circle: [cx, cy, r],
                stroke,
                width,
                fill,
            } => {
                let at = position(*cx, *cy)?;
                let radius = number(r * bp);
                let (x, y) = sheet.project((*cx, *cy));
                if x.abs().max(y.abs()) + r * sheet.scale > 16_383. {
                    return Err(msg::tikz_dimensions().into());
                }
                let stroke = color(&mut colors, stroke);
                let fill = color(&mut colors, fill);
                let width = number(width * bp);
                writeln!(
                    body,
                    r"\draw[draw={stroke},fill={fill},line width={width}bp{dash}] {at} circle[radius={radius}bp];"
                )
                .expect("write to string");
            }
            Paint::Segment {
                line: [a, b, c, d],
                stroke,
                width,
            }
            | Paint::Arrow {
                arrow: [a, b, c, d, ..],
                stroke,
                width,
                ..
            } => {
                let ink = color(&mut colors, stroke);
                let tip = position(*c, *d)?;
                writeln!(
                    body,
                    r"\draw[{ink},line width={}bp{dash}] {} -- {tip};",
                    number(width * bp),
                    position(*a, *b)?
                )
                .expect("write to string");
                if let Paint::Arrow {
                    arrow: [_, _, _, _, e, f, g, h],
                    tail,
                    open,
                    ..
                } = paint
                {
                    if *open {
                        writeln!(
                            body,
                            r"\draw[{ink},line width={}bp,line join=round] {} -- {tip} -- {};",
                            number(width * bp),
                            position(*e, *f)?,
                            position(*g, *h)?
                        )
                        .unwrap();
                    } else {
                        writeln!(
                            body,
                            r"\fill[{ink}] {tip} -- {} -- {} -- cycle;",
                            position(*e, *f)?,
                            position(*g, *h)?
                        )
                        .unwrap();
                    }
                    if let Some([i, j, k, l]) = tail {
                        writeln!(
                            body,
                            r"\fill[{ink}] {} -- {} -- {} -- cycle;",
                            position(*a, *b)?,
                            position(*i, *j)?,
                            position(*k, *l)?
                        )
                        .unwrap();
                    }
                }
            }
            Paint::Path {
                path,
                stroke,
                width,
                fill,
                ..
            } => {
                use kurbo::{PathEl::*, QuadBez};
                let ink = color(&mut colors, stroke);
                let fill = color(&mut colors, fill);
                let mut last = kurbo::Point::ZERO;
                let mut geometry = String::new();
                for &e in path {
                    match e {
                        MoveTo(p) => {
                            if !geometry.is_empty() {
                                geometry.push(' ');
                            }
                            write!(geometry, "{}", position(p.x, p.y)?).unwrap();
                            last = p;
                        }
                        LineTo(p) => {
                            write!(geometry, " -- {}", position(p.x, p.y)?).unwrap();
                            last = p;
                        }
                        QuadTo(a, b) => {
                            let q = QuadBez::new(last, a, b).raise();
                            write!(
                                geometry,
                                " .. controls {} and {} .. {}",
                                position(q.p1.x, q.p1.y)?,
                                position(q.p2.x, q.p2.y)?,
                                position(b.x, b.y)?
                            )
                            .unwrap();
                            last = b;
                        }
                        CurveTo(a, b, c) => {
                            write!(
                                geometry,
                                " .. controls {} and {} .. {}",
                                position(a.x, a.y)?,
                                position(b.x, b.y)?,
                                position(c.x, c.y)?
                            )
                            .unwrap();
                            last = c;
                        }
                        ClosePath => geometry.push_str(" -- cycle"),
                    }
                }
                writeln!(body,r"\draw[draw={ink},fill={fill},nonzero rule,line width={}bp,line join=round{dash}] {geometry};",number(width*bp)).unwrap();
            }
            Paint::Mark {
                strokes,
                stroke,
                width,
            } => {
                let ink = color(&mut colors, stroke);
                for path in strokes {
                    let points = path
                        .iter()
                        .map(|&(px, py)| position(px, py))
                        .collect::<Result<Vec<_>, _>>()?;
                    writeln!(
                        body,
                        r"\draw[{ink},line width={}bp,line join=round{dash}] {};",
                        number(width * bp),
                        points.join(" -- ")
                    )
                    .unwrap();
                }
            }
            Paint::Triangle {
                triangle: [a, b, c, d, e, f],
                fill,
                stroke,
                width,
            } => {
                let ink = color(&mut colors, stroke);
                let fill = color(&mut colors, fill);
                writeln!(
                    body,
                    r"\draw[draw={ink},fill={fill},line width={}bp,line join=round{dash}] {} -- {} -- {} -- cycle;",
                    number(width * bp),
                    position(*a, *b)?,
                    position(*c, *d)?,
                    position(*e, *f)?
                )
                .expect("write to string");
            }
            Paint::Label(label) => {
                let ink = color(&mut colors, &label.color);
                let (sin, cos) = label.rotation.to_radians().sin_cos();
                let rotation = number(-label.rotation);
                for (part, dx, dy) in &label.parts {
                    // Rotate each baseline origin about the text block, then rotate the node in TeX's y-up system.
                    let at = position(x + dx * cos - dy * sin, y + dx * sin + dy * cos)?;
                    let size = number(part.size * bp);
                    let leading = number(1.2 * part.size * bp);
                    let content = if part.math {
                        let style = if part.display { r"\displaystyle " } else { "" };
                        format!("${style}{}$", math_source(&part.source)?)
                    } else {
                        format!(r"\sffamily {}", literal(&part.source))
                    };
                    let font = format!(r"\fontsize{{{size}bp}}{{{leading}bp}}\selectfont");
                    writeln!(
                        body,
                        r"\node[text={ink},rotate={rotation},font={{{font}}}] at {at} {{{content}}};"
                    )
                    .expect("write to string");
                }
            }
        }
        if component {
            body.push_str("\\end{scope}\n");
        }
        if style.opacity.is_some() {
            body.push_str("\\end{scope}\n");
        }
    }
    let mut out = String::from(
        r"% !TeX program = xelatex
\documentclass[tikz,border=0pt]{standalone}
\usepackage{mathtools,amssymb}
",
    );
    match font {
        crate::MathFont::ComputerModern => out.push_str("\\usepackage{unicode-math}\n"),
        crate::MathFont::Times => out.push_str(
            "% Times math preset; editable TeX reflows text.\n\\usepackage{newtxtext,newtxmath}\n",
        ),
    }
    if body.chars().any(|c| matches!(c as u32, 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef | 0x20000..=0x323af)) {
        out.push_str("% Set the CJK font here to match the original drawing.\n\\usepackage[scheme=plain,fontset=fandol]{ctex}\n");
    }
    for hex in colors {
        writeln!(out, r"\definecolor{{gt{hex}}}{{HTML}}{{{hex}}}").expect("write to string");
    }
    writeln!(out, r"\begin{{document}}
\begin{{tikzpicture}}[x=0.75bp,y=-0.75bp,every node/.style={{anchor=base west,inner sep=0pt,outer sep=0pt}}]
\clip (0,0) rectangle {opposite};
\fill[white] (0,0) rectangle {opposite};").expect("write to string");
    out.push_str(&body);
    out.push_str("\\end{tikzpicture}\n\\end{document}\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        labels::{Content, Label},
        text::Block,
    };

    #[test]
    fn math_exports_operators_and_alignment_but_rejects_non_math_commands() {
        for source in [
            r"A\_1",
            r"\vec{F}=m\vec{g}",
            r"\text{当 } x \ge 0,\quad \sum_{i=1}^n \sin(\alpha_i) + \frac{a}{b}",
            r"\begin{aligned}a&=b\\c&=d\end{aligned}",
        ] {
            assert_eq!(math_source(source).unwrap(), source);
        }
        for source in [
            r"\input{external}",
            r"\end{document}",
            r"\begin{filecontents}",
            r"x%comment",
            r"x^^5cinput",
            r"\csname input\endcsname",
        ] {
            assert!(math_source(source).is_err(), "{source}");
        }
    }

    #[test]
    fn plain_text_escapes_tex_and_keeps_unicode_and_spaces() {
        assert_eq!(
            literal(r"温度 5%_#&^\{}~$"),
            r"温度\ 5\%\_\#\&\textasciicircum{}\textbackslash{}\{\}\textasciitilde{}\$"
        );
    }

    #[test]
    fn rotation_moves_baselines_and_rotates_each_inline_formula() {
        let block = Block::parse(
            r#""$x$\n$y$""#,
            ["auto", "left", "-90", "20", "1.5"].into_iter(),
        )
        .unwrap();
        let label = Label::new(
            Content::Block(block),
            "#123456".into(),
            crate::MathFont::default(),
        )
        .unwrap();
        let shape = Paint::Label(label);
        let tex = write(
            [(&shape, (10., 20.), &crate::Style::default())].into_iter(),
            crate::MathFont::default(),
        )
        .unwrap();
        assert_eq!(tex.matches("rotate=90,").count(), 2);
        assert!(tex.contains(r"at (10,20) {$x$}"));
        assert!(tex.contains(r"at (40,20) {$y$}"));
        assert!(tex.contains(r"\fontsize{15bp}{18bp}"));
    }

    #[test]
    fn arrow_exports_both_edges_and_tip_in_page_coordinates() {
        let shape = Paint::Arrow {
            arrow: [0., 1., 10., 1., 8., 0., 8., 2.],
            tail: None,
            open: false,
            stroke: "#ff00aa".into(),
            width: 3.,
        };
        let tex = write(
            [(&shape, (0., 0.), &crate::Style::default())].into_iter(),
            crate::MathFont::default(),
        )
        .unwrap();
        assert!(tex.contains(r"\definecolor{gtff00aa}{HTML}{ff00aa}"));
        assert!(tex.contains(r"line width=2.25bp] (0,1) -- (10,1);"));
        assert!(tex.contains(r"\fill[gtff00aa] (10,1) -- (8,0) -- (8,2) -- cycle;"));
    }
}
