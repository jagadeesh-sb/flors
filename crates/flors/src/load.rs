//! Load MODFLOW 6 input files back into flors.
//!
//! Not built yet: the loader wave fills this in. The signatures below are fixed so other
//! modules and tests can be written against them.
use crate::package::Error;
use crate::sim::Simulation;
use std::path::Path;

/// Read `mfsim.nam` in `dir` and every file it names into a [`Simulation`].
pub fn load_simulation(dir: impl AsRef<Path>) -> Result<Simulation, Error> {
    let _ = dir.as_ref();
    unimplemented!("load_simulation is not built yet")
}
