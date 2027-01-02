//! Retained page primitives shared by the desktop and every vector writer.
mod build;
mod chart;
mod graphic;
mod label_layout;
mod marks;
mod outputs;
mod plots;

use crate::{Frame, Scene};
pub use graphic::{Graphic, Handle, HiddenPoint};
use graphic::{Ink, InkKind};
use label_layout::Placement;
use std::collections::BTreeMap;

pub struct Picture {
    pub svg: String,
    pub warnings: Vec<String>,
    pub frame: Frame,
}

#[derive(Clone)]
pub struct DisplayList {
    pub nodes: BTreeMap<u64, Graphic>,
    /// Only for manipulating inputs of a selected object. Never painted into the page.
    pub hidden_points: Vec<HiddenPoint>,
    pub frame: Frame,
    pub warnings: Vec<String>,
    pub publication_error: Option<String>,
    pub plot_diagnostics: Vec<(u32, usize, &'static str)>,
    /// Localized diagnostic messages paired by stable object identity and reason.
    pub plot_diagnostic_details: Vec<(u32, usize, &'static str, String, bool)>,
    plot_cache: BTreeMap<u32, plots::CachedPlot>,
    quality: f64,
    math_font: crate::MathFont,
    unbounded: bool,
}

pub fn render(scene: &Scene) -> Result<Picture, String> {
    let list = DisplayList::build(scene, None)?;
    Ok(Picture {
        svg: list.svg(),
        warnings: list.warnings,
        frame: list.frame,
    })
}
