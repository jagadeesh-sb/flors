//! Cell-by-cell budget files for `flors.CellBudgetFile`.
use crate::err::{open_err, query_err};
use crate::heads::matrix;
use flors::output::BudgetData;
use flors::{CellBudgetFile as Cbc, Selection};
use numpy::ndarray::Array3;
use numpy::{IntoPyArray, PyArray1, PyArray2};
use pyo3::prelude::*;
use pyo3::IntoPyObjectExt;
use std::path::PathBuf;

/// Integer header fields: kstp, kper, ncol, nrow, nlay, imeth.
type Ints = (i32, i32, i32, i32, i32, i32);
/// Text header fields, blanks removed: text, modelnam, paknam, modelnam2, paknam2.
type Names = (String, String, String, String, String);

/// A budget file indexed in memory.
#[pyclass(module = "flors._flors", frozen)]
pub struct CellBudgetFile {
    inner: Cbc,
}

#[pymethods]
impl CellBudgetFile {
    /// Read and index `path`.
    #[new]
    fn new(path: PathBuf) -> PyResult<Self> {
        Ok(CellBudgetFile {
            inner: Cbc::open(path).map_err(open_err)?,
        })
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    /// (nlay, nrow, ncol) from the first record that is not FLOW-JA-FACE.
    #[getter]
    fn shape(&self) -> (usize, usize, usize) {
        self.inner.shape()
    }

    /// Distinct simulation times.
    fn times(&self) -> Vec<f64> {
        self.inner.times().to_vec()
    }

    /// Distinct zero-based (kstp, kper).
    fn kstpkper(&self) -> Vec<(i32, i32)> {
        self.inner.kstpkper()
    }

    /// Distinct budget terms, blanks removed.
    fn record_names(&self) -> Vec<String> {
        self.inner.record_names()
    }

    /// Distinct `paknam` (or `paknam2` when `to`), blanks removed.
    fn package_names(&self, to: bool) -> Vec<String> {
        self.inner.package_names(to)
    }

    /// Integer fields of every header.
    fn header_ints(&self) -> Vec<Ints> {
        let h = self.inner.headers().iter();
        h.map(|h| (h.kstp, h.kper, h.ncol, h.nrow, h.nlay, h.imeth))
            .collect()
    }

    /// delt, pertim and totim of every header.
    fn header_floats(&self) -> Vec<(f64, f64, f64)> {
        let h = self.inner.headers().iter();
        h.map(|h| (h.delt, h.pertim, h.totim)).collect()
    }

    /// Text fields of every header.
    fn header_names(&self) -> Vec<Names> {
        let h = self.inner.headers().iter();
        h.map(|h| {
            let c = |s: &String| s.clone();
            (
                c(&h.text),
                c(&h.modelnam),
                c(&h.paknam),
                c(&h.modelnam2),
                c(&h.paknam2),
            )
        })
        .collect()
    }

    /// Record numbers matching every given filter, FloPy's way of matching names.
    #[pyo3(signature = (idx=None, kstpkper=None, totim=None, text=None, paknam=None, paknam2=None))]
    fn indices(
        &self,
        idx: Option<usize>,
        kstpkper: Option<(i32, i32)>,
        totim: Option<f64>,
        text: Option<String>,
        paknam: Option<String>,
        paknam2: Option<String>,
    ) -> PyResult<Vec<usize>> {
        let sel = Selection {
            idx,
            kstpkper,
            totim,
            text,
            paknam,
            paknam2,
        };
        self.inner.get_indices(&sel).map_err(query_err)
    }

    /// Record `idx`: an (nlay, nrow, ncol) array, or for a list record the tuple
    /// (aux names, node, node2, q, aux columns).
    fn record<'py>(&self, py: Python<'py>, idx: usize) -> PyResult<Bound<'py, PyAny>> {
        match self.inner.get_record(idx).map_err(query_err)? {
            BudgetData::Array(v) => {
                let h = &self.inner.headers()[idx];
                let d = |v: i32| v.unsigned_abs() as usize;
                let a = Array3::from_shape_vec((d(h.nlay), d(h.nrow), d(h.ncol)), v)
                    .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
                a.into_pyarray(py).into_bound_py_any(py)
            }
            BudgetData::List(d) => {
                let aux: Vec<_> = d.aux.into_iter().map(|a| a.into_pyarray(py)).collect();
                let cols = (
                    d.aux_names,
                    d.node.into_pyarray(py),
                    d.node2.into_pyarray(py),
                    d.q.into_pyarray(py),
                    aux,
                );
                cols.into_bound_py_any(py)
            }
        }
    }

    /// Record `idx` spread over the grid: values (0 where no entry falls) and the mask
    /// that is true where no entry falls.
    #[allow(clippy::type_complexity)]
    fn full3d<'py>(
        &self,
        py: Python<'py>,
        idx: usize,
        variable: &str,
    ) -> PyResult<(Bound<'py, PyArray1<f64>>, Bound<'py, PyArray1<bool>>)> {
        let v = self.inner.full3d(idx, variable).map_err(query_err)?;
        let mask: Vec<bool> = v.iter().map(Option::is_none).collect();
        let vals: Vec<f64> = v.into_iter().map(|x| x.unwrap_or(0.0)).collect();
        Ok((vals.into_pyarray(py), mask.into_pyarray(py)))
    }

    /// Time series of `q` for one term at zero-based (layer, row, col) cells.
    fn ts<'py>(
        &self,
        py: Python<'py>,
        text: &str,
        cells: Vec<(usize, usize, usize)>,
    ) -> PyResult<Bound<'py, PyArray2<f64>>> {
        let rows = self.inner.get_ts(text, &cells).map_err(query_err)?;
        matrix(py, rows, cells.len() + 1)
    }
}
