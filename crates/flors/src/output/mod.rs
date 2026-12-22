//! Read MODFLOW 6 output (arrays, budgets, grids, listing budgets, observations) the way
//! FloPy 3.12.0 reads it, from the exact bytes MODFLOW 6 wrote.
mod budget;
mod budget_query;
mod bytes;
mod grb;
mod head;
mod listbudget;
mod obs;

pub use budget::{BudgetData, BudgetHeader, CellBudgetFile, ListData};
pub use budget_query::Selection;
pub use grb::{GrbEntry, GrbFile, GrbValue};
pub use head::{read_heads, HeadFile, LayerHeader, Record};
pub use listbudget::{ListBudget, VOLUME_KEY};
pub use obs::ObsFile;
