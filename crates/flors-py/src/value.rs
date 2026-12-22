//! Package values between flors and Python: tokens, records, list rows and arrays.
use flors::{Array, Tok, Value};
use numpy::IntoPyArray;
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyFloat, PyInt, PyString, PyTuple};
use pyo3::IntoPyObjectExt;

/// One token as a Python value; cell ids become tuples of zero-based ints, as in FloPy.
pub fn tok_py<'py>(py: Python<'py>, t: &Tok) -> PyResult<Bound<'py, PyAny>> {
    match t {
        Tok::Int(i) => i.into_bound_py_any(py),
        Tok::Num(x) => x.into_bound_py_any(py),
        Tok::Str(s) => s.into_bound_py_any(py),
        Tok::Cell(c) => Ok(PyTuple::new(py, c)?.into_any()),
    }
}

/// A Python value as one token. A tuple is a cell id; numpy scalars pass as ints or floats.
pub fn py_tok(ob: &Bound<'_, PyAny>) -> PyResult<Tok> {
    if let Ok(t) = ob.cast::<PyTuple>() {
        let ids: Vec<usize> = t.extract()?;
        return Ok(Tok::Cell(ids));
    }
    if ob.is_instance_of::<PyString>() {
        return Ok(Tok::Str(ob.extract()?));
    }
    if ob.is_instance_of::<PyBool>() {
        return Err(PyTypeError::new_err("a list entry cannot be a bool"));
    }
    if ob.is_instance_of::<PyInt>() {
        return Ok(Tok::Int(ob.extract()?));
    }
    if ob.is_instance_of::<PyFloat>() {
        return Ok(Tok::Num(ob.extract()?));
    }
    // numpy integer scalars are not PyInt subclasses; index() accepts exactly those.
    if let Ok(i) = ob.call_method0("__index__") {
        return Ok(Tok::Int(i.extract()?));
    }
    Ok(Tok::Num(ob.extract()?))
}

fn row_py<'py>(py: Python<'py>, r: &[Tok]) -> PyResult<Bound<'py, PyAny>> {
    let items = r
        .iter()
        .map(|t| tok_py(py, t))
        .collect::<PyResult<Vec<_>>>()?;
    Ok(PyTuple::new(py, items)?.into_any())
}

/// A stored value as Python: arrays as flat float arrays of `n` values (FACTOR applied),
/// records as one tuple, lists as a list of tuples.
pub fn value_py<'py>(py: Python<'py>, v: &Value, n: usize) -> PyResult<Bound<'py, PyAny>> {
    match v {
        Value::Flag(b) => b.into_bound_py_any(py),
        Value::Int(i) => i.into_bound_py_any(py),
        Value::Num(x) => x.into_bound_py_any(py),
        Value::Str(s) => s.into_bound_py_any(py),
        Value::Array(a) => Ok(a.values(n).into_pyarray(py).into_any()),
        Value::Record(r) => row_py(py, r),
        Value::Rows(rows) => {
            let out = rows
                .iter()
                .map(|r| row_py(py, r))
                .collect::<PyResult<Vec<_>>>()?;
            out.into_bound_py_any(py)
        }
    }
}

/// A Python value as a scalar option: bool, int, float or text.
pub fn py_scalar(ob: &Bound<'_, PyAny>) -> PyResult<Value> {
    if ob.is_instance_of::<PyBool>() {
        return Ok(Value::Flag(ob.extract()?));
    }
    match py_tok(ob)? {
        Tok::Int(i) => Ok(Value::Int(i)),
        Tok::Num(x) => Ok(Value::Num(x)),
        Tok::Str(s) => Ok(Value::Str(s)),
        Tok::Cell(_) => Err(PyTypeError::new_err("a scalar option cannot be a tuple")),
    }
}

/// Flat numbers as an array; whole-number variables keep integer storage.
pub fn array_value(values: Vec<f64>, ints: bool) -> Value {
    if ints {
        Value::Array(Array::Ints(values.iter().map(|v| *v as i64).collect()))
    } else {
        Value::Array(Array::Values(values))
    }
}

/// Python rows (sequences of entries) as list rows.
pub fn py_rows(rows: Vec<Vec<Bound<'_, PyAny>>>) -> PyResult<Value> {
    let rows = rows
        .iter()
        .map(|r| r.iter().map(py_tok).collect::<PyResult<Vec<_>>>())
        .collect::<PyResult<Vec<_>>>()?;
    Ok(Value::Rows(rows))
}
