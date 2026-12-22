//! Read MODFLOW 6 output (arrays, budgets, grids, listing budgets, observations) the way
//! FloPy 3.12.0 reads it, from the exact bytes MODFLOW 6 wrote.
mod bytes;
mod head;

pub use head::{read_heads, HeadFile, LayerHeader, Record};
