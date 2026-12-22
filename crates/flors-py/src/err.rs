//! flors errors as the Python exceptions FloPy raises for the same failure.
use pyo3::exceptions::{PyFileNotFoundError, PyOSError, PyValueError};
use pyo3::PyErr;
use std::io;

/// A file that will not open (FileNotFoundError) or is not what it claims (ValueError).
pub fn open_err(e: io::Error) -> PyErr {
    match e.kind() {
        io::ErrorKind::NotFound => PyFileNotFoundError::new_err(e.to_string()),
        io::ErrorKind::InvalidData => PyValueError::new_err(e.to_string()),
        _ => PyOSError::new_err(e.to_string()),
    }
}

/// A time, record or name that is not in the file.
pub fn query_err(e: io::Error) -> PyErr {
    PyValueError::new_err(e.to_string())
}

/// A refused package value, unreadable input or failed write.
pub fn pkg_err(e: flors::Error) -> PyErr {
    match e {
        flors::Error::Io(io) => open_err(io),
        other => PyValueError::new_err(other.to_string()),
    }
}
