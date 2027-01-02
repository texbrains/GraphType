//! Coordinate mapping and bounded adaptive math-domain sampling.
//! Finite probes cannot prove continuity of arbitrary expressions: uncertain
//! intervals are omitted, never joined across a detected jump or undefined value.
mod budget;
mod clip;
mod conic;
mod coordinates;
mod implicit;
mod parametric;
mod sampling;
#[cfg(test)]
mod tests;

pub(crate) use budget::SampleBudget;
pub(crate) use conic::sample_conic;
pub use conic::{Conic, ConicClass, ConicForm};
pub use coordinates::CoordinateSystem;
pub(crate) use implicit::sample_implicit;
pub(crate) use parametric::{sample_curve, CurveCost};
pub(crate) use sampling::{sample, PlotSamples};
