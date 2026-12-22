//! Dependent-variable files (heads, concentrations, temperatures) for `flors.HeadFile`.
use crate::err::{open_err, query_err};
use flors::output::Record;
use numpy::ndarray::{Array2, Array3, Array4};
use numpy::{IntoPyArray, PyArray2, PyArray3, PyArray4};
use pyo3::prelude::*;
use std::path::PathBuf;

/// The header fields of one saved layer, in FloPy's record-array order.
type Header = (i32, i32, f64, f64, String, usize, usize, usize);

/// A head file indexed in memory; arrays are decoded when asked for.
#[pyclass(module = "flors._flors", frozen)]
pub struct HeadFile {
    inner: flors::HeadFile,
}

fn array3(py: Python<'_>, r: Record) -> PyResult<Bound<'_, PyArray3<f64>>> {
    let a = Array3::from_shape_vec((r.nlay, r.nrow, r.ncol), r.data)
        .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
    Ok(a.into_pyarray(py))
}

#[pymethods]
impl HeadFile {
    /// Read and index `path`.
    #[new]
    fn new(path: PathBuf) -> PyResult<Self> {
        let inner = flors::HeadFile::open(path).map_err(open_err)?;
        Ok(HeadFile { inner })
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    /// Highest layer number in the file.
    #[getter]
    fn nlay(&self) -> usize {
        self.inner.nlay()
    }

    /// Rows in the first record.
    #[getter]
    fn nrow(&self) -> usize {
        self.inner.nrow()
    }

    /// Values per row in the first record.
    #[getter]
    fn ncol(&self) -> usize {
        self.inner.ncol()
    }

    /// Every layer header: kstp, kper, pertim, totim, text, ncol, nrow, ilay.
    fn headers(&self) -> Vec<Header> {
        let h = self.inner.headers().iter();
        h.map(|h| {
            let t = h.text.clone();
            (h.kstp, h.kper, h.pertim, h.totim, t, h.ncol, h.nrow, h.ilay)
        })
        .collect()
    }

    /// Distinct simulation times, in file order.
    fn times(&self) -> Vec<f64> {
        self.inner.times().to_vec()
    }

    /// Zero-based (kstp, kper) of each time.
    fn kstpkper(&self) -> Vec<(i32, i32)> {
        self.inner.kstpkper()
    }

    /// The (nlay, nrow, ncol) array at a simulation time.
    fn data_totim<'py>(&self, py: Python<'py>, totim: f64) -> PyResult<Bound<'py, PyArray3<f64>>> {
        array3(py, self.inner.get_data_totim(totim).map_err(query_err)?)
    }

    /// The array at a zero-based (kstp, kper).
    fn data_kstpkper<'py>(
        &self,
        py: Python<'py>,
        kstp: i32,
        kper: i32,
    ) -> PyResult<Bound<'py, PyArray3<f64>>> {
        let r = self.inner.get_data_kstpkper(kstp, kper);
        array3(py, r.map_err(query_err)?)
    }

    /// The array at the time of layer record `idx`.
    fn data_idx<'py>(&self, py: Python<'py>, idx: usize) -> PyResult<Bound<'py, PyArray3<f64>>> {
        array3(py, self.inner.get_data_idx(idx).map_err(query_err)?)
    }

    /// The array at the last time in the file.
    fn data_last<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray3<f64>>> {
        array3(py, self.inner.get_data_last().map_err(query_err)?)
    }

    /// Every time's array, (ntimes, nlay, nrow, ncol); `nodata` becomes NaN.
    fn alldata<'py>(&self, py: Python<'py>, nodata: f64) -> PyResult<Bound<'py, PyArray4<f64>>> {
        let all = self.inner.get_alldata(nodata).map_err(query_err)?;
        let (nl, nr, nc) = all.first().map_or((0, 0, 0), |r| (r.nlay, r.nrow, r.ncol));
        let n = all.len();
        let flat: Vec<f64> = all.into_iter().flat_map(|r| r.data).collect();
        let a = Array4::from_shape_vec((n, nl, nr, nc), flat)
            .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
        Ok(a.into_pyarray(py))
    }

    /// Time series at zero-based (layer, row, col) cells: (ntimes, ncells + 1), totim first.
    fn ts<'py>(
        &self,
        py: Python<'py>,
        cells: Vec<(usize, usize, usize)>,
    ) -> PyResult<Bound<'py, PyArray2<f64>>> {
        let rows = self.inner.get_ts(&cells).map_err(query_err)?;
        matrix(py, rows, cells.len() + 1)
    }
}

/// Rows of equal length as a 2-D array; `width` gives the shape when there are no rows.
pub fn matrix(
    py: Python<'_>,
    rows: Vec<Vec<f64>>,
    width: usize,
) -> PyResult<Bound<'_, PyArray2<f64>>> {
    let n = rows.len();
    let flat: Vec<f64> = rows.into_iter().flatten().collect();
    let a = Array2::from_shape_vec((n, width), flat)
        .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
    Ok(a.into_pyarray(py))
}
