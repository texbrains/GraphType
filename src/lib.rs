//! Editable geometry shared by desktop, headless rendering and automation.
mod construction;
mod frame;
mod geometry;
mod labels;
pub mod messages;
mod model;
mod paint;
mod placement;
mod publication;
mod render;
mod style;
mod subset;
mod syntax;
pub mod text;
mod tikz;
mod vector;

pub use construction::Shape;
pub use frame::Frame;
pub use geometry::{Circle, Point};
pub use model::{Document, Edit, Editor, Item, Scene};
pub use publication::Format;
pub use render::{render, DisplayList, Graphic, Handle, HiddenPoint, Picture};
pub use style::{ArrowStyle, Dash, Style, StyleEdit};
pub use syntax::{Declaration, Kind};
