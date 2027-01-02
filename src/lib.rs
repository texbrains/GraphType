//! Editable geometry shared by desktop, headless rendering and automation.
mod construction;
mod frame;
mod geometry;
mod labels;
mod measurement;
pub mod messages;
mod model;
pub mod numeric;
mod paint;
mod placement;
pub mod plot;
#[doc(hidden)]
pub mod profile;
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
pub use measurement::{Measurement, Quantity, Unit};
pub use model::{
    ArrangeMode, Clipboard, Document, Edit, Editor, Item, MathFont, PublicationScale, Scene,
};
pub use publication::{Format, PdfPage};
pub use render::{render, DisplayList, Graphic, Handle, HiddenPoint, Picture};
pub use style::{ArrowStyle, Dash, Style, StyleEdit};
pub use syntax::{Declaration, GeometryAccessor, Kind};

pub use geometry::{PathSpec, PathVerb, MAX_PATH_SEGMENTS};
pub use plot::{Conic, ConicClass, ConicForm};

pub use geometry::{
    RegionError, RegionGeometry, RegionOp, RegionSpec, Relation, MAX_REGIONS, MAX_REGION_EDGES,
    MAX_REGION_INPUTS,
};

pub use geometry::{
    CurveBody, CurveGeometry, CurveOp, ExpressionCurve, FieldGeometry, MAX_CURVE_OPERATIONS,
};
