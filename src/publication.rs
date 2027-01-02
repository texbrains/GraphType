//! Publication uses the same paper positions and selected glyphs as the canvas.
mod sheet;
mod svg;
use crate::messages as msg;
pub use sheet::PdfPage;
pub(crate) use sheet::Sheet;
pub(crate) use svg::{svg, svg_in};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Svg,
    Text,
    Embedded,
    Tikz,
}

impl Format {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "svg" => Ok(Self::Svg),
            "svg-text" => Ok(Self::Text),
            "svg-embedded" => Ok(Self::Embedded),
            "tikz" => Ok(Self::Tikz),
            _ => Err(msg::unknown_format().into()),
        }
    }
}
