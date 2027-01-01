//! Geometric evaluation facade. Projection and typesetting never enter this layer.
mod evaluate;
mod plan;
mod shape;

pub(crate) use plan::Construction;
pub use shape::Shape;
