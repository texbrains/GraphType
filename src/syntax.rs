//! Line-based geometry declarations and token-preserving source edits.

mod declaration;
mod editing;
mod parser;
mod program;

pub use declaration::{Declaration, GeometryAccessor, Kind};
pub(crate) use editing::instantiate;
pub use editing::{
    move_point, remove_lines, rename, set_curve, set_curve_operation, set_expression_point,
    set_function, set_path, set_plane_curve, set_region, set_scalar, set_slider,
};
pub(crate) use parser::{coordinate, validate_formula};
pub use program::compile;
pub(crate) use program::{check_source_budget, Location, Program};

// Declaration count, input size and dependency fan-out are separate budgets.
// Sampling/instancing will need their own resource limits rather than declarations.
pub(crate) const MAX_DECLARATIONS: usize = 2048;
const MAX_SOURCE_BYTES: usize = 8 * 1024 * 1024;
const MAX_REFERENCES: usize = 16_384;
const MAX_LEGEND_ROWS: usize = 256;
const MAX_COORDINATE_SYSTEMS: usize = 64;
const MAX_NUMERIC_NODES: usize = 131_072;

#[cfg(test)]
mod tests;
