//! Editable geometry shared by desktop, headless rendering and automation.
mod construction;
mod frame;
mod geometry;
pub mod messages;
mod model;
mod render;
mod syntax;

pub use construction::Shape;
pub use frame::Frame;
pub use geometry::{Circle, Point};
pub use model::{Document, Edit, Editor, Item, Scene};
pub use render::{render, Handle, Picture};
pub use syntax::{Declaration, Kind};
