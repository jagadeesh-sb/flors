//! Header text exactly as MODFLOW 6 wrote it. flors trims labels, but FloPy's record arrays
//! keep the 16 padded bytes, and MODFLOW 6 pads some labels on the left (`     TEMPERATURE`)
//! and others on the right (`HEAD            `), so the padding cannot be rebuilt from the
//! trimmed text. These scans read only the bytes the flors readers have already checked.
use crate::err::open_err;
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use std::path::PathBuf;

fn i32_at(b: &[u8], at: usize) -> usize {
    let v = i32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    v.unsigned_abs() as usize
}

/// The 16-byte text of every layer record of a head file, in file order.
#[pyfunction]
pub fn head_texts(py: Python<'_>, path: PathBuf) -> PyResult<Vec<Bound<'_, PyBytes>>> {
    let b = std::fs::read(path).map_err(open_err)?;
    let mut out = Vec::new();
    let mut at = 0;
    while at + 52 <= b.len() {
        out.push(PyBytes::new(py, &b[at + 24..at + 40]));
        at += 52 + 8 * i32_at(&b, at + 40) * i32_at(&b, at + 44);
    }
    Ok(out)
}

/// text, modelnam, paknam, modelnam2 and paknam2 of every budget record as 16-byte strings;
/// the four names are empty for array records, which carry none.
#[pyfunction]
pub fn budget_texts(py: Python<'_>, path: PathBuf) -> PyResult<Vec<Vec<Bound<'_, PyBytes>>>> {
    let b = std::fs::read(path).map_err(open_err)?;
    let mut out = Vec::new();
    let mut at = 0;
    while at + 64 <= b.len() {
        let mut row = vec![PyBytes::new(py, &b[at + 8..at + 24])];
        let n = i32_at(&b, at + 24) * i32_at(&b, at + 28) * i32_at(&b, at + 32);
        let imeth = i32_at(&b, at + 36);
        at += 64;
        if imeth == 6 {
            row.extend((0..4).map(|k| PyBytes::new(py, &b[at + 16 * k..at + 16 * (k + 1)])));
            at += 64;
            let naux = i32_at(&b, at) - 1;
            let nlist = i32_at(&b, at + 4 + 16 * naux);
            at += 8 + 16 * naux + nlist * (16 + 8 * naux);
        } else {
            row.extend((0..4).map(|_| PyBytes::new(py, b"")));
            at += 8 * n;
        }
        out.push(row);
    }
    Ok(out)
}
