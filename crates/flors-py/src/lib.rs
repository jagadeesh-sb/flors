//! The native part of the `flors` Python package. Each class wraps one flors type; the
//! FloPy-shaped methods (names, argument handling, record arrays) live in the pure-Python
//! package around it, so this layer only moves data between Rust and numpy.
mod budget;
mod build;
mod build_child;
mod err;
mod grb;
mod grid;
mod heads;
mod intersect;
mod raw;
mod sim;
mod text;
mod ugrid;
mod value;
mod zonbud;

use pyo3::prelude::*;

#[pymodule]
fn _flors(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<heads::HeadFile>()?;
    m.add_class::<budget::CellBudgetFile>()?;
    m.add_class::<grb::GrbFile>()?;
    m.add_class::<text::ListBudget>()?;
    m.add_class::<text::ObsFile>()?;
    m.add_class::<grid::StructuredGrid>()?;
    m.add_class::<grid::VertexGrid>()?;
    m.add_class::<ugrid::UnstructuredGrid>()?;
    m.add_class::<intersect::GridIntersect>()?;
    m.add_class::<sim::Simulation>()?;
    build::register(m)?;
    m.add_function(wrap_pyfunction!(grid::georef_coords, m)?)?;
    m.add_function(wrap_pyfunction!(raw::head_texts, m)?)?;
    m.add_function(wrap_pyfunction!(raw::budget_texts, m)?)?;
    m.add_class::<zonbud::ZoneBudgetTable>()?;
    m.add_function(wrap_pyfunction!(zonbud::zonbud_write_zone, m)?)?;
    m.add_function(wrap_pyfunction!(zonbud::zonbud_write_input, m)?)?;
    m.add_function(wrap_pyfunction!(zonbud::zonbud_run, m)?)?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}
