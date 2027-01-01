//! Coordinate mapping and bounded adaptive math-domain sampling.
//! Finite probes cannot prove continuity of arbitrary expressions: uncertain
//! intervals are omitted, never joined across a detected jump or undefined value.
mod budget;
mod clip;
mod coordinates;
mod parametric;
mod sampling;
#[cfg(test)]
mod tests;

pub(crate) use budget::SampleBudget;
pub use coordinates::CoordinateSystem;
pub(crate) use parametric::{sample_curve, CurveCost};
pub(crate) use sampling::{sample, PlotSamples};
