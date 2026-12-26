//! Editable geometry shared by desktop, headless rendering and automation.
mod construction;
mod frame;
mod geometry;
pub mod messages;
mod model;
mod paint;
mod placement;
mod render;
mod syntax;

pub use construction::Shape;
pub use frame::Frame;
pub use geometry::{Circle, Point};
pub use model::{Document, Edit, Editor, Item, Scene};
pub use render::{render, DisplayList, Graphic, Handle, Picture};
pub use syntax::{Declaration, Kind};
