//! Building a simulation from nothing for `flors.mf6.MFSimulation()` and the generated
//! package classes. These are free functions on `sim::Simulation`, not methods, because
//! PyO3 allows one `#[pymethods]` block per class and that one lives in `sim.rs`.
use crate::err::pkg_err;
use crate::sim::Simulation;
use crate::value::py_tok;
use flors::sim::{Exchange, SolutionGroup};
use flors::{dfn, Array, Package, Value};
use pyo3::exceptions::{PyKeyError, PyValueError};
use pyo3::prelude::*;
use std::path::PathBuf;

/// One variable of a definition file: (block, name, kind, shape, flags, default_value,
/// members), the flags being (optional, in_record, block_variable, removed, layered,
/// is_array, tagged).
type VarRow = (
    String,
    String,
    String,
    String,
    (bool, bool, bool, bool, bool, bool, bool),
    Option<String>,
    Vec<String>,
);

/// (component, multi_package, file type) of every embedded definition file, sorted.
#[pyfunction]
pub fn spec_components() -> Vec<(String, bool, String)> {
    let mut out: Vec<_> = dfn::specs()
        .values()
        .map(|s| (s.component.clone(), s.multi_package, s.ftype()))
        .collect();
    out.sort();
    out
}

/// Every variable of `component`, in definition order.
#[pyfunction]
pub fn spec_variables(component: &str) -> PyResult<Vec<VarRow>> {
    let spec = dfn::spec(component)
        .ok_or_else(|| PyKeyError::new_err(format!("no definition file '{component}'")))?;
    let row = |v: &dfn::VarSpec| {
        (
            v.block.clone(),
            v.name.clone(),
            v.kind.clone(),
            v.shape.clone(),
            (
                v.optional,
                v.in_record,
                v.block_variable,
                v.removed,
                v.layered,
                v.is_array(),
                v.tagged,
            ),
            v.default_value.clone(),
            v.members.clone(),
        )
    };
    Ok(spec.blocks.iter().flat_map(|(_, vs)| vs).map(row).collect())
}

/// An empty simulation named `name` that writes to `ws`.
#[pyfunction]
pub fn new_simulation(name: &str, ws: PathBuf) -> PyResult<Simulation> {
    let inner = flors::Simulation::new(name, ws).map_err(pkg_err)?;
    Ok(Simulation { inner })
}

/// Add a model of type `mtype` (gwf, gwt, gwe, prt) whose name file is `nam`.
#[pyfunction]
pub fn add_model(
    mut sim: PyRefMut<'_, Simulation>,
    mtype: &str,
    name: &str,
    nam: &str,
) -> PyResult<()> {
    let m = sim.inner.add_model(mtype, name).map_err(pkg_err)?;
    m.options.fname = nam.into();
    Ok(())
}

fn model_mut<'a>(s: &'a mut flors::Simulation, name: &str) -> PyResult<&'a mut flors::Model> {
    s.get_model_mut(name)
        .ok_or_else(|| PyKeyError::new_err(format!("no model called '{name}'")))
}

/// The package at position `i` of an owner, in the order `sim.rs` numbers them: for a
/// model the name file then its packages; for the simulation mfsim.nam, TDIS, solutions,
/// exchanges.
pub fn pkg_mut<'a>(
    s: &'a mut flors::Simulation,
    owner: Option<&str>,
    i: usize,
) -> PyResult<&'a mut Package> {
    let found = match owner {
        Some(name) => {
            let m = model_mut(s, name)?;
            std::iter::once(&mut m.options)
                .chain(&mut m.packages)
                .nth(i)
        }
        None => {
            let mut all = vec![&mut s.options, &mut s.tdis];
            all.extend(s.solutions.iter_mut().map(|(p, _)| p));
            all.extend(s.exchanges.iter_mut().map(|e| &mut e.package));
            all.into_iter().nth(i)
        }
    };
    found.ok_or_else(|| PyKeyError::new_err(format!("no package {i}")))
}

fn new_package(component: &str, fname: &str, pname: Option<String>) -> PyResult<Package> {
    let mut p = Package::new(component, fname).map_err(pkg_err)?;
    p.pname = pname;
    Ok(p)
}

/// Add a model package, TDIS (which replaces the one there) or a solution, and return its
/// position as `sim.rs` numbers it.
#[pyfunction]
#[pyo3(signature = (sim, owner, component, fname, pname=None))]
pub fn add_package(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    component: &str,
    fname: &str,
    pname: Option<String>,
) -> PyResult<usize> {
    let p = new_package(component, fname, pname)?;
    let s = &mut sim.inner;
    if let Some(name) = owner {
        let m = model_mut(s, name)?;
        m.packages.push(p);
        return Ok(m.packages.len());
    }
    if component == "sim-tdis" {
        s.tdis = p;
        return Ok(1);
    }
    if component.starts_with("sln-") {
        s.solutions.push((p, Vec::new()));
        return Ok(1 + s.solutions.len());
    }
    Err(PyValueError::new_err(format!(
        "{component} is not a simulation-level package"
    )))
}

/// Add an exchange of type `etype` (e.g. `GWF6-GWT6`) between two models.
#[pyfunction]
#[pyo3(signature = (sim, etype, fname, model_a, model_b, pname=None))]
pub fn add_exchange(
    mut sim: PyRefMut<'_, Simulation>,
    etype: &str,
    fname: &str,
    model_a: &str,
    model_b: &str,
    pname: Option<String>,
) -> PyResult<()> {
    let comp = format!("exg-{}", etype.to_ascii_lowercase().replace(['6', '-'], ""));
    let package = new_package(&comp, fname, pname)?;
    sim.inner.exchanges.push(Exchange {
        etype: etype.to_ascii_uppercase(),
        package,
        model_a: model_a.into(),
        model_b: model_b.into(),
    });
    Ok(())
}

/// Take out the package at position `i` of an owner (not a name file or TDIS).
#[pyfunction]
pub fn remove_package(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
) -> PyResult<()> {
    let s = &mut sim.inner;
    let gone = |n: usize| PyKeyError::new_err(format!("no removable package {n}"));
    if let Some(name) = owner {
        let m = model_mut(s, name)?;
        if i == 0 || i > m.packages.len() {
            return Err(gone(i));
        }
        m.packages.remove(i - 1);
        return Ok(());
    }
    let n_sol = s.solutions.len();
    match i {
        k if k >= 2 && k < 2 + n_sol => {
            s.solutions.remove(k - 2);
        }
        k if k >= 2 + n_sol && k < 2 + n_sol + s.exchanges.len() => {
            s.exchanges.remove(k - 2 - n_sol);
        }
        k => return Err(gone(k)),
    }
    Ok(())
}

/// Write the one solution group of mfsim.nam: `order` lists the solutions in it (positions
/// in the solution list) and `models` the models each solution solves.
#[pyfunction]
pub fn set_solutions(
    mut sim: PyRefMut<'_, Simulation>,
    order: Vec<usize>,
    models: Vec<Vec<String>>,
) -> PyResult<()> {
    let s = &mut sim.inner;
    if models.len() != s.solutions.len() || order.iter().any(|&i| i >= models.len()) {
        return Err(PyValueError::new_err(
            "solution lists do not match the solutions",
        ));
    }
    for ((_, ms), new) in s.solutions.iter_mut().zip(models) {
        *ms = new;
    }
    s.solution_groups = vec![SolutionGroup {
        mxiter: None,
        solutions: order,
    }];
    Ok(())
}

/// Give every variable with a definition-file default and no value that default, as FloPy
/// does for a package built without it; the names filled.
#[pyfunction]
pub fn fill_defaults(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
) -> PyResult<Vec<String>> {
    Ok(pkg_mut(&mut sim.inner, owner, i)?.fill_defaults())
}

/// Take a variable out, so it is not written (FloPy's `set_data(None)`).
#[pyfunction]
#[pyo3(signature = (sim, owner, i, name, kper=None))]
pub fn unset(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    name: &str,
    kper: Option<usize>,
) -> PyResult<()> {
    let p = pkg_mut(&mut sim.inner, owner, i)?;
    match kper {
        None => p.unset(name),
        Some(k) => p.unset_in(k, name),
    };
    Ok(())
}

fn constant(v: f64, ints: bool) -> Array {
    if ints {
        Array::ConstInt(v as i64)
    } else {
        Array::Const(v)
    }
}

/// Set an array as CONSTANT values: one for the whole grid, or one per layer (LAYERED), as
/// FloPy writes a scalar or a list of layer values.
#[pyfunction]
#[pyo3(signature = (sim, owner, i, name, values, ints, layered, kper=None))]
#[allow(clippy::too_many_arguments)]
pub fn set_constant(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    name: &str,
    values: Vec<f64>,
    ints: bool,
    layered: bool,
    kper: Option<usize>,
) -> PyResult<()> {
    let a = match (layered, values.as_slice()) {
        (false, [v]) => constant(*v, ints),
        (true, vs) if !vs.is_empty() => {
            Array::Layered(vs.iter().map(|v| constant(*v, ints)).collect())
        }
        _ => {
            return Err(PyValueError::new_err(
                "one value, or one per layer, is needed",
            ))
        }
    };
    let p = pkg_mut(&mut sim.inner, owner, i)?;
    match kper {
        None => p.set(name, Value::Array(a)),
        Some(k) => p.set_in(k, name, Value::Array(a)),
    }
    .map_err(pkg_err)?;
    Ok(())
}

/// Set a list of words as one record, as an option such as AUXILIARY holds them.
#[pyfunction]
#[pyo3(signature = (sim, owner, i, name, words, kper=None))]
pub fn set_record(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    name: &str,
    words: Vec<Bound<'_, PyAny>>,
    kper: Option<usize>,
) -> PyResult<()> {
    let toks = words.iter().map(py_tok).collect::<PyResult<Vec<_>>>()?;
    let p = pkg_mut(&mut sim.inner, owner, i)?;
    match kper {
        None => p.set(name, Value::Record(toks)),
        Some(k) => p.set_in(k, name, Value::Record(toks)),
    }
    .map_err(pkg_err)?;
    Ok(())
}

/// Add an OBS `continuous` block that writes `fileout`, binary when asked, to a model's
/// OBS package.
#[pyfunction]
pub fn add_continuous(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    fileout: &str,
    binary: bool,
    rows: Vec<Vec<Bound<'_, PyAny>>>,
) -> PyResult<()> {
    let rows = rows
        .iter()
        .map(|r| r.iter().map(py_tok).collect::<PyResult<Vec<_>>>())
        .collect::<PyResult<Vec<_>>>()?;
    pkg_mut(&mut sim.inner, owner, i)?
        .add_continuous(fileout, binary, rows)
        .map_err(pkg_err)?;
    Ok(())
}

/// Add the build functions, and those of `build_child`, to the native module.
pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    use crate::build_child as c;
    m.add_function(wrap_pyfunction!(spec_components, m)?)?;
    m.add_function(wrap_pyfunction!(spec_variables, m)?)?;
    m.add_function(wrap_pyfunction!(new_simulation, m)?)?;
    m.add_function(wrap_pyfunction!(add_model, m)?)?;
    m.add_function(wrap_pyfunction!(add_package, m)?)?;
    m.add_function(wrap_pyfunction!(add_exchange, m)?)?;
    m.add_function(wrap_pyfunction!(remove_package, m)?)?;
    m.add_function(wrap_pyfunction!(set_solutions, m)?)?;
    m.add_function(wrap_pyfunction!(fill_defaults, m)?)?;
    m.add_function(wrap_pyfunction!(unset, m)?)?;
    m.add_function(wrap_pyfunction!(set_constant, m)?)?;
    m.add_function(wrap_pyfunction!(set_record, m)?)?;
    m.add_function(wrap_pyfunction!(add_continuous, m)?)?;
    m.add_function(wrap_pyfunction!(c::add_child, m)?)?;
    m.add_function(wrap_pyfunction!(c::remove_children, m)?)?;
    m.add_function(wrap_pyfunction!(c::child_variables, m)?)?;
    m.add_function(wrap_pyfunction!(c::child_indices, m)?)?;
    m.add_function(wrap_pyfunction!(c::child_get, m)?)?;
    m.add_function(wrap_pyfunction!(c::child_set_rows, m)?)?;
    m.add_function(wrap_pyfunction!(c::child_set_scalar, m)?)?;
    m.add_function(wrap_pyfunction!(c::child_set_array, m)?)?;
    m.add_function(wrap_pyfunction!(c::child_add_continuous, m)?)?;
    Ok(())
}
