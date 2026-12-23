//! A loaded simulation for `flors.MFSimulation`. Packages are addressed by owner (None for
//! the simulation, else a model name) and position, so Python objects stay small handles and
//! every edit lands in the one flors simulation that is written and run.
use crate::err::pkg_err;
use crate::value::{array_value, py_rows, py_scalar, value_py};
use flors::{Package, Value};
use pyo3::exceptions::{PyKeyError, PyValueError};
use pyo3::prelude::*;
use std::path::PathBuf;

/// What the Python side needs to know about one variable of a package.
type VarInfo = (String, String, String, bool, Vec<Member>);

/// One member of a record or list row: (name, shape, kind, optional).
type Member = (String, String, String, bool);

/// A MODFLOW 6 simulation held in memory.
#[pyclass(module = "flors._flors")]
pub struct Simulation {
    pub(crate) inner: flors::Simulation,
}

fn sim_packages(s: &flors::Simulation) -> Vec<&Package> {
    let mut out = vec![&s.options, &s.tdis];
    out.extend(s.solutions.iter().map(|(p, _)| p));
    out.extend(s.exchanges.iter().map(|e| &e.package));
    out
}

impl Simulation {
    fn model(&self, name: &str) -> PyResult<&flors::Model> {
        let n = name.to_ascii_lowercase();
        self.inner
            .models
            .iter()
            .find(|m| m.name.to_ascii_lowercase() == n)
            .ok_or_else(|| PyKeyError::new_err(format!("no model called '{name}'")))
    }

    fn packages(&self, owner: Option<&str>) -> PyResult<Vec<&Package>> {
        Ok(match owner {
            None => sim_packages(&self.inner),
            Some(m) => {
                let m = self.model(m)?;
                std::iter::once(&m.options).chain(&m.packages).collect()
            }
        })
    }

    fn pkg(&self, owner: Option<&str>, i: usize) -> PyResult<&Package> {
        self.packages(owner)?
            .get(i)
            .copied()
            .ok_or_else(|| PyKeyError::new_err(format!("no package {i}")))
    }

    fn pkg_mut(&mut self, owner: Option<&str>, i: usize) -> PyResult<&mut Package> {
        let s = &mut self.inner;
        let found = match owner {
            None => {
                let mut all = vec![&mut s.options, &mut s.tdis];
                all.extend(s.solutions.iter_mut().map(|(p, _)| p));
                all.extend(s.exchanges.iter_mut().map(|e| &mut e.package));
                all.into_iter().nth(i)
            }
            Some(name) => {
                let n = name.to_ascii_lowercase();
                let m = s
                    .models
                    .iter_mut()
                    .find(|m| m.name.to_ascii_lowercase() == n);
                m.and_then(|m| {
                    std::iter::once(&mut m.options)
                        .chain(&mut m.packages)
                        .nth(i)
                })
            }
        };
        found.ok_or_else(|| PyKeyError::new_err(format!("no package {i}")))
    }

    fn put(
        &mut self,
        owner: Option<&str>,
        i: usize,
        name: &str,
        kper: Option<usize>,
        v: Value,
    ) -> PyResult<()> {
        let p = self.pkg_mut(owner, i)?;
        match kper {
            None => p.set(name, v),
            Some(k) => p.set_in(k, name, v),
        }
        .map_err(pkg_err)?;
        Ok(())
    }
}

#[pymethods]
impl Simulation {
    /// Read `mfsim.nam` in `ws` and every file it names.
    #[staticmethod]
    fn load(py: Python<'_>, ws: PathBuf) -> PyResult<Self> {
        let inner = py.detach(|| flors::load_simulation(ws)).map_err(pkg_err)?;
        Ok(Simulation { inner })
    }

    /// The workspace that `write` and `run` use.
    #[getter]
    fn ws(&self) -> PathBuf {
        self.inner.ws.clone()
    }

    #[setter]
    fn set_ws(&mut self, ws: PathBuf) {
        self.inner.ws = ws;
    }

    /// (name, type without the 6) of every model, in name-file order.
    fn models(&self) -> Vec<(String, String)> {
        let m = &self.inner.models;
        m.iter()
            .map(|m| (m.name.clone(), m.mtype.clone()))
            .collect()
    }

    /// (component, file name, package name) of every package of an owner.
    #[pyo3(signature = (owner=None))]
    fn package_list(&self, owner: Option<&str>) -> PyResult<Vec<(String, String, Option<String>)>> {
        let ps = self.packages(owner)?;
        Ok(ps
            .iter()
            .map(|p| (p.spec.component.clone(), p.fname.clone(), p.pname.clone()))
            .collect())
    }

    /// Settable variables of a package: (name, (kind, shape, block, is_array, members)),
    /// each member as (name, shape, kind, optional): shapes count repeated members such as
    /// PXDP, and kinds and optional flags give FloPy's column names.
    #[pyo3(signature = (owner, i))]
    fn variables(&self, owner: Option<&str>, i: usize) -> PyResult<Vec<(String, VarInfo)>> {
        let spec = self.pkg(owner, i)?.spec;
        let vars = spec.blocks.iter().flat_map(|(_, v)| v);
        let settable = vars.filter(|v| !v.in_record && !v.block_variable && !v.removed);
        let info = |v: &flors::dfn::VarSpec| {
            let member = |m: &String| match spec.member(&v.block, m) {
                Some(s) => (m.clone(), s.shape.clone(), s.kind.clone(), s.optional),
                None => (m.clone(), String::new(), String::new(), false),
            };
            let i = (
                v.kind.clone(),
                v.shape.clone(),
                v.block.clone(),
                v.is_array(),
                v.members.iter().map(member).collect(),
            );
            (v.name.clone(), i)
        };
        Ok(settable.map(info).collect())
    }

    /// One-based indices of the blocks called `block` (stress periods).
    fn indices(&self, owner: Option<&str>, i: usize, block: &str) -> PyResult<Vec<usize>> {
        Ok(self.pkg(owner, i)?.indices(block))
    }

    /// A stored value, or None when the file does not give it. `n` is the cell count used
    /// to expand array constants; `kper` is the one-based block index.
    #[pyo3(signature = (owner, i, name, kper=None, n=0))]
    fn get<'py>(
        &self,
        py: Python<'py>,
        owner: Option<&str>,
        i: usize,
        name: &str,
        kper: Option<usize>,
        n: usize,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        let p = self.pkg(owner, i)?;
        let v = match kper {
            None => p.get(name),
            Some(k) => p.get_in(k, name),
        };
        v.map(|v| value_py(py, v, n)).transpose()
    }

    /// Replace an array with flat values in file order.
    #[pyo3(signature = (owner, i, name, values, ints, kper=None))]
    fn set_array(
        &mut self,
        owner: Option<&str>,
        i: usize,
        name: &str,
        values: Vec<f64>,
        ints: bool,
        kper: Option<usize>,
    ) -> PyResult<()> {
        self.put(owner, i, name, kper, array_value(values, ints))
    }

    /// Replace a list (stress-period rows, perioddata, ...) with rows of entries.
    #[pyo3(signature = (owner, i, name, rows, kper=None))]
    fn set_rows(
        &mut self,
        owner: Option<&str>,
        i: usize,
        name: &str,
        rows: Vec<Vec<Bound<'_, PyAny>>>,
        kper: Option<usize>,
    ) -> PyResult<()> {
        self.put(owner, i, name, kper, py_rows(rows)?)
    }

    /// Replace a scalar option or dimension, or with `kper` a period keyword such as
    /// STEADY-STATE.
    #[pyo3(signature = (owner, i, name, value, kper=None))]
    fn set_scalar(
        &mut self,
        owner: Option<&str>,
        i: usize,
        name: &str,
        value: Bound<'_, PyAny>,
        kper: Option<usize>,
    ) -> PyResult<()> {
        self.put(owner, i, name, kper, py_scalar(&value)?)
    }

    /// Write every input file into the workspace.
    fn write(&self, py: Python<'_>) -> PyResult<()> {
        py.detach(|| self.inner.write()).map_err(pkg_err)
    }

    /// Run MODFLOW 6 in the workspace; True on normal termination.
    fn run(&self, py: Python<'_>, exe: PathBuf) -> PyResult<bool> {
        if !exe.exists() && exe.components().count() > 1 {
            return Err(PyValueError::new_err(format!(
                "no MODFLOW 6 at {}",
                exe.display()
            )));
        }
        py.detach(|| self.inner.run(&exe)).map_err(pkg_err)
    }
}
