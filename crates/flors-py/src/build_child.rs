//! Child packages (time series, observations) of a built package: FloPy's
//! `observations=` and `timeseries=` arguments, `pkg.obs.initialize` and
//! `pkg.ts.initialize`. A child is addressed by its parent (owner and position, as in
//! `sim.rs`) and its position among the parent's children.
use crate::build::pkg_mut;
use crate::err::pkg_err;
use crate::sim::Simulation;
use crate::value::{array_value, py_rows, py_scalar, value_py};
use flors::{Package, Tok, Value};
use pyo3::exceptions::PyKeyError;
use pyo3::prelude::*;

/// (name, (kind, shape, block, is_array, members)), the shape `sim.rs` gives Python.
type VarInfo = (String, (String, String, String, bool, Vec<Member>));
type Member = (String, String, String, bool);

fn child<'a>(
    sim: &'a mut Simulation,
    owner: Option<&str>,
    i: usize,
    j: usize,
) -> PyResult<&'a mut Package> {
    pkg_mut(&mut sim.inner, owner, i)?
        .children
        .get_mut(j)
        .ok_or_else(|| PyKeyError::new_err(format!("no child package {j}")))
}

/// Add a child package of `component` (e.g. `utl-ts`) written as `fname`; its position.
#[pyfunction]
pub fn add_child(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    component: &str,
    fname: &str,
) -> PyResult<usize> {
    let p = Package::new(component, fname).map_err(pkg_err)?;
    let parent = pkg_mut(&mut sim.inner, owner, i)?;
    parent.children.push(p);
    Ok(parent.children.len() - 1)
}

/// Drop every child package of `component` from a parent.
#[pyfunction]
pub fn remove_children(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    component: &str,
) -> PyResult<()> {
    let parent = pkg_mut(&mut sim.inner, owner, i)?;
    parent.children.retain(|c| c.spec.component != component);
    Ok(())
}

/// Settable variables of a child package.
#[pyfunction]
pub fn child_variables(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    j: usize,
) -> PyResult<Vec<VarInfo>> {
    let spec = child(&mut sim, owner, i, j)?.spec;
    let vars = spec.blocks.iter().flat_map(|(_, v)| v);
    let settable = vars.filter(|v| !v.in_record && !v.block_variable && !v.removed);
    let info = |v: &flors::dfn::VarSpec| {
        let member = |m: &String| match spec.member(&v.block, m) {
            Some(s) => (m.clone(), s.shape.clone(), s.kind.clone(), s.optional),
            None => (m.clone(), String::new(), String::new(), false),
        };
        let members = v.members.iter().map(member).collect();
        let i = (
            v.kind.clone(),
            v.shape.clone(),
            v.block.clone(),
            v.is_array(),
            members,
        );
        (v.name.clone(), i)
    };
    Ok(settable.map(info).collect())
}

/// One-based indices of a child's numbered blocks.
#[pyfunction]
pub fn child_indices(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    j: usize,
    block: &str,
) -> PyResult<Vec<usize>> {
    Ok(child(&mut sim, owner, i, j)?.indices(block))
}

/// A child's stored value, or None.
#[pyfunction]
#[pyo3(signature = (sim, owner, i, j, name, kper=None, n=0))]
#[allow(clippy::too_many_arguments)]
pub fn child_get<'py>(
    py: Python<'py>,
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    j: usize,
    name: &str,
    kper: Option<usize>,
    n: usize,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let p = child(&mut sim, owner, i, j)?;
    let v = match kper {
        None => p.get(name),
        Some(k) => p.get_in(k, name),
    };
    v.map(|v| value_py(py, v, n)).transpose()
}

fn put(p: &mut Package, name: &str, kper: Option<usize>, v: Value) -> PyResult<()> {
    match kper {
        None => p.set(name, v),
        Some(k) => p.set_in(k, name, v),
    }
    .map_err(pkg_err)?;
    Ok(())
}

/// Replace a child's list or record with rows of entries.
#[pyfunction]
#[pyo3(signature = (sim, owner, i, j, name, rows, kper=None))]
#[allow(clippy::too_many_arguments)]
pub fn child_set_rows(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    j: usize,
    name: &str,
    rows: Vec<Vec<Bound<'_, PyAny>>>,
    kper: Option<usize>,
) -> PyResult<()> {
    put(child(&mut sim, owner, i, j)?, name, kper, py_rows(rows)?)
}

/// Replace a child's scalar option.
#[pyfunction]
#[pyo3(signature = (sim, owner, i, j, name, value, kper=None))]
#[allow(clippy::too_many_arguments)]
pub fn child_set_scalar(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    j: usize,
    name: &str,
    value: Bound<'_, PyAny>,
    kper: Option<usize>,
) -> PyResult<()> {
    put(
        child(&mut sim, owner, i, j)?,
        name,
        kper,
        py_scalar(&value)?,
    )
}

/// Replace a child's array with flat values.
#[pyfunction]
#[pyo3(signature = (sim, owner, i, j, name, values, ints, kper=None))]
#[allow(clippy::too_many_arguments)]
pub fn child_set_array(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    j: usize,
    name: &str,
    values: Vec<f64>,
    ints: bool,
    kper: Option<usize>,
) -> PyResult<()> {
    put(
        child(&mut sim, owner, i, j)?,
        name,
        kper,
        array_value(values, ints),
    )
}

/// Add an OBS `continuous` block that writes `fileout`, binary when asked.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
pub fn child_add_continuous(
    mut sim: PyRefMut<'_, Simulation>,
    owner: Option<&str>,
    i: usize,
    j: usize,
    fileout: &str,
    binary: bool,
    rows: Vec<Vec<Bound<'_, PyAny>>>,
) -> PyResult<()> {
    let rows = match py_rows(rows)? {
        Value::Rows(r) => r,
        _ => Vec::<Vec<Tok>>::new(),
    };
    child(&mut sim, owner, i, j)?
        .add_continuous(fileout, binary, rows)
        .map_err(pkg_err)?;
    Ok(())
}
