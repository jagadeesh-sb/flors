//! flors: build, write, run and read MODFLOW 6 models from Rust.
//!
//! Every package is described by the official MODFLOW 6 definition files embedded in the
//! library (130 files; `common.dfn` holds shared text, not a component), so every component
//! they define can be written and every variable name is checked
//! against its definition before anything reaches disk.
pub mod dfn;
pub mod grid;
pub mod load;
pub mod model_grid;
pub mod output;
pub mod package;
pub mod sim;
pub mod time;
pub mod value;
pub mod zonebudget;

pub use load::load_simulation;
pub use model_grid::ModelGrid;
pub use output::{read_heads, Record};
pub use output::{CellBudgetFile, GrbFile, HeadFile, ListBudget, ObsFile, Selection};
pub use package::{Error, Package};
pub use sim::{Model, Simulation};
pub use time::ModelTime;
pub use value::{Array, Tok, Value};
pub use zonebudget::{ZoneBudget6, ZoneFile6};
