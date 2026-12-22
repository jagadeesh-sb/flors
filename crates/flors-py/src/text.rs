//! Listing-file budgets and observation or CSV output for `flors.Mf6ListBudget` and
//! `flors.Mf6Obs`.
use crate::err::open_err;
use crate::heads::matrix;
use numpy::PyArray2;
use pyo3::prelude::*;
use std::path::PathBuf;

/// The budget tables of one listing file.
#[pyclass(module = "flors._flors", frozen)]
pub struct ListBudget {
    inner: flors::ListBudget,
}

#[pymethods]
impl ListBudget {
    /// Read the tables of `path` whose title contains `key` (default: the GWF volume key).
    #[new]
    #[pyo3(signature = (path, key=None))]
    fn new(path: PathBuf, key: Option<&str>) -> PyResult<Self> {
        Ok(ListBudget {
            inner: flors::ListBudget::open(path, key).map_err(open_err)?,
        })
    }

    /// Budget entry names in table order.
    #[getter]
    fn entries(&self) -> Vec<String> {
        self.inner.entries.clone()
    }

    /// Rates: one row per budget, one column per entry.
    fn inc<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<f64>>> {
        matrix(py, self.inner.inc.clone(), self.inner.entries.len())
    }

    /// Cumulative amounts: one row per budget, one column per entry.
    fn cum<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<f64>>> {
        matrix(py, self.inner.cum.clone(), self.inner.entries.len())
    }

    /// Total time of each budget.
    #[getter]
    fn totim(&self) -> Vec<f64> {
        self.inner.totim.clone()
    }

    /// Time step length of each budget.
    #[getter]
    fn tslen(&self) -> Vec<f64> {
        self.inner.tslen.clone()
    }

    /// Zero-based (kstp, kper) of each budget.
    #[getter]
    fn kstpkper(&self) -> Vec<(i32, i32)> {
        self.inner.kstpkper.clone()
    }
}

/// Observation or CSV output: named columns, one row per time.
#[pyclass(module = "flors._flors", frozen)]
pub struct ObsFile {
    inner: flors::ObsFile,
}

#[pymethods]
impl ObsFile {
    /// Read `path`: binary when `binary` is true, CSV when false, and told apart by the
    /// file's first bytes when None.
    #[new]
    #[pyo3(signature = (path, binary=None))]
    fn new(path: PathBuf, binary: Option<bool>) -> PyResult<Self> {
        let inner = match binary {
            None => flors::ObsFile::open(path),
            Some(true) => flors::ObsFile::read_binary(path),
            Some(false) => flors::ObsFile::read_csv(path),
        };
        Ok(ObsFile {
            inner: inner.map_err(open_err)?,
        })
    }

    /// Column names, `totim` included.
    #[getter]
    fn columns(&self) -> Vec<String> {
        self.inner.columns.clone()
    }

    /// The values: one row per time, one column per name.
    fn data<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<f64>>> {
        matrix(py, self.inner.data.clone(), self.inner.columns.len())
    }
}
