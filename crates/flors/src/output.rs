//! Read MODFLOW 6 binary output: head (and other dependent-variable) files.
use std::path::Path;

/// One saved array: time step, period, time, text label and values (layer, row, col order).
#[derive(Debug, Clone)]
pub struct Record {
    pub kstp: i32,
    pub kper: i32,
    pub totim: f64,
    pub text: String,
    pub nlay: usize,
    pub nrow: usize,
    pub ncol: usize,
    pub data: Vec<f64>,
}

impl Record {
    pub fn get(&self, lay: usize, row: usize, col: usize) -> f64 {
        self.data[(lay * self.nrow + row) * self.ncol + col]
    }
}

/// Read every record of a structured-grid head file, grouping layers of the same time.
pub fn read_heads(path: impl AsRef<Path>) -> std::io::Result<Vec<Record>> {
    let b = std::fs::read(path)?;
    let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "truncated head file");
    let i4 = |o: usize| -> std::io::Result<i32> {
        Ok(i32::from_le_bytes(
            b.get(o..o + 4).ok_or_else(bad)?.try_into().unwrap(),
        ))
    };
    let mut out: Vec<Record> = Vec::new();
    let mut pos = 0;
    while pos + 52 <= b.len() {
        let (kstp, kper) = (i4(pos)?, i4(pos + 4)?);
        let totim = f64::from_le_bytes(b[pos + 16..pos + 24].try_into().unwrap());
        let text = String::from_utf8_lossy(&b[pos + 24..pos + 40])
            .trim()
            .to_string();
        let (ncol, nrow, ilay) = (
            i4(pos + 40)? as usize,
            i4(pos + 44)? as usize,
            i4(pos + 48)? as usize,
        );
        pos += 52;
        let n = ncol * nrow;
        let vals = b.get(pos..pos + 8 * n).ok_or_else(bad)?;
        pos += 8 * n;
        let layer = vals
            .chunks_exact(8)
            .map(|c| f64::from_le_bytes(c.try_into().unwrap()));
        match out.last_mut() {
            Some(r) if r.kstp == kstp && r.kper == kper && ilay == r.nlay + 1 => {
                r.data.extend(layer);
                r.nlay += 1;
            }
            _ => out.push(Record {
                kstp,
                kper,
                totim,
                text,
                nlay: 1,
                nrow,
                ncol,
                data: layer.collect(),
            }),
        }
    }
    Ok(out)
}
