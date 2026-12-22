//! Binary grid files for `flors.MfGrdFile`.
use crate::err::open_err;
use flors::output::GrbValue;
use flors::GrbFile as Grb;
use numpy::IntoPyArray;
use pyo3::prelude::*;
use pyo3::IntoPyObjectExt;
use std::path::PathBuf;

/// A binary grid file: its type, version and every variable in file order.
#[pyclass(module = "flors._flors", frozen)]
pub struct GrbFile {
    inner: Grb,
}

#[pymethods]
impl GrbFile {
    /// Read `path`.
    #[new]
    fn new(path: PathBuf) -> PyResult<Self> {
        Ok(GrbFile {
            inner: Grb::open(path).map_err(open_err)?,
        })
    }

    /// DIS, DISV, DISU, DIS2D, DISV2D or DISV1D.
    #[getter]
    fn grid_type(&self) -> String {
        self.inner.grid_type.clone()
    }

    /// File version.
    #[getter]
    fn version(&self) -> i32 {
        self.inner.version
    }

    /// Every variable: (name, type, ndim, shape slowest first, value). Integer arrays are
    /// int32 and real arrays float64, as stored.
    #[allow(clippy::type_complexity)]
    fn entries<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Vec<(String, String, usize, Vec<usize>, Bound<'py, PyAny>)>> {
        let mut out = Vec::with_capacity(self.inner.entries.len());
        for e in &self.inner.entries {
            let v = match &e.value {
                GrbValue::Int(i) => i.into_bound_py_any(py)?,
                GrbValue::Double(d) => d.into_bound_py_any(py)?,
                GrbValue::Ints(v) => v.clone().into_pyarray(py).into_any(),
                GrbValue::Doubles(v) => v.clone().into_pyarray(py).into_any(),
                GrbValue::Text(s) => s.into_bound_py_any(py)?,
            };
            out.push((e.key.clone(), e.dtype.clone(), e.ndim, e.shape.clone(), v));
        }
        Ok(out)
    }
}
