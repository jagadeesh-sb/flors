//! Observation output (FloPy's `Mf6Obs`) and other MODFLOW 6 CSV output such as budget CSV
//! files (FloPy's `CsvFile`).
//!
//! CSV: a header line `time,NAME1,NAME2,...` then one row per time. FloPy renames `time` to
//! `totim` and numbers repeated names `NAME_1`, `NAME_2`.
//! Binary: 100 characters (`cont single` or `cont double`, then the name length at
//! character 12), the number of observations, the names, then rows of totim and values.
use super::bytes::{bad, missing, read_file, Cursor};
use std::io;
use std::path::Path;

/// Observation or CSV output: named columns, one row per time.
#[derive(Debug, Clone, PartialEq)]
pub struct ObsFile {
    /// Column names as FloPy's record array has them, `totim` included.
    pub columns: Vec<String>,
    /// One row per time, one value per column. Integer columns (KPER, KSTP, NULL) are
    /// stored as exact f64 values.
    pub data: Vec<Vec<f64>>,
}

impl ObsFile {
    /// Read a CSV or binary file, telling them apart by the `cont ` that starts every binary
    /// observation file. (FloPy's automatic check always picks CSV, so binary files there
    /// need `isBinary=True`.)
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let b = read_file(path.as_ref())?;
        if b.starts_with(b"cont ") {
            Self::from_binary(&b)
        } else {
            Self::from_csv_text(&String::from_utf8_lossy(&b))
        }
    }

    /// Read a CSV file.
    pub fn read_csv(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::from_csv_text(&String::from_utf8_lossy(&read_file(path.as_ref())?))
    }

    /// Read a binary observation file.
    pub fn read_binary(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::from_binary(&read_file(path.as_ref())?)
    }

    /// Parse CSV text.
    pub fn from_csv_text(text: &str) -> io::Result<Self> {
        let mut lines = text.lines();
        let head = lines.next().ok_or_else(|| bad("empty CSV file"))?;
        let mut columns: Vec<String> = Vec::new();
        for name in head.trim_end().split(',') {
            let mut n = name.to_string();
            let mut k = 1;
            while columns.contains(&n) {
                n = format!("{name}_{k}");
                k += 1;
            }
            columns.push(n);
        }
        columns = time_first(columns)?;
        let int_col: Vec<bool> = columns.iter().map(|c| is_int_column(c)).collect();
        let mut data = Vec::new();
        for (n, line) in lines.enumerate() {
            let line = line.split('#').next().unwrap_or("");
            if line.trim().is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split(',').collect();
            if fields.len() != columns.len() {
                return Err(bad(format!(
                    "line {} has {} columns instead of {}",
                    n + 2,
                    fields.len(),
                    columns.len()
                )));
            }
            let row = fields
                .iter()
                .zip(&int_col)
                .map(|(f, &int)| field(f, int))
                .collect::<io::Result<Vec<f64>>>()?;
            data.push(row);
        }
        Ok(ObsFile { columns, data })
    }

    /// Parse a binary observation file. A partial last row is dropped, as FloPy does.
    pub fn from_binary(b: &[u8]) -> io::Result<Self> {
        let mut c = Cursor::new(b);
        let control = c.text(100)?;
        if !control.starts_with("cont") {
            return Err(bad("not a continuous observation file"));
        }
        let double = control
            .get(5..11)
            .is_some_and(|s| s.eq_ignore_ascii_case("double"));
        let lenobsname: usize = control
            .get(11..)
            .and_then(|s| s.trim().parse().ok())
            .ok_or_else(|| bad(format!("no name length in {control:?}")))?;
        let nobs = usize::try_from(c.i32()?).map_err(|_| bad("negative observation count"))?;
        let mut columns = vec!["totim".to_string()];
        for _ in 0..nobs {
            columns.push(c.text(lenobsname)?);
        }
        let width = if double { 8 } else { 4 };
        let rowbytes = width * (nobs + 1);
        let mut data = Vec::new();
        while b.len() - c.pos >= rowbytes {
            let row = (0..=nobs)
                .map(|_| {
                    if double {
                        c.f64()
                    } else {
                        c.f32().map(f64::from)
                    }
                })
                .collect::<io::Result<Vec<f64>>>()?;
            data.push(row);
        }
        Ok(ObsFile { columns, data })
    }

    fn time_col(&self) -> usize {
        self.columns.iter().position(|c| c == "totim").unwrap_or(0)
    }

    /// Observation names: every column but `totim`.
    pub fn obsnames(&self) -> Vec<String> {
        let t = self.time_col();
        let names = self.columns.iter().enumerate().filter(|&(i, _)| i != t);
        names.map(|(_, c)| c.clone()).collect()
    }

    /// Number of observations.
    pub fn nobs(&self) -> usize {
        self.columns.len() - 1
    }

    /// Number of times.
    pub fn ntimes(&self) -> usize {
        self.data.len()
    }

    /// Simulation time of every row.
    pub fn times(&self) -> Vec<f64> {
        let t = self.time_col();
        self.data.iter().map(|r| r[t]).collect()
    }

    /// One column over time (`totim` or an observation name).
    pub fn column(&self, name: &str) -> Option<Vec<f64>> {
        let i = self.columns.iter().position(|c| c == name)?;
        Some(self.data.iter().map(|r| r[i]).collect())
    }

    /// The row at a simulation time (exact match, as FloPy).
    pub fn row_at(&self, totim: f64) -> io::Result<&[f64]> {
        let t = self.time_col();
        self.data
            .iter()
            .find(|r| r[t] == totim)
            .map(|r| r.as_slice())
            .ok_or_else(|| missing(format!("totim {totim} not in observation file")))
    }
}

/// FloPy names the time column `totim`; a file with no time column cannot be read.
fn time_first(mut columns: Vec<String>) -> io::Result<Vec<String>> {
    if let Some(i) = columns.iter().position(|c| c == "time" || c == "TIME") {
        columns[i] = "totim".into();
    } else if !columns.iter().any(|c| c == "totim") {
        return Err(bad("CSV file has no time column"));
    }
    Ok(columns.into_iter().map(|c| c.trim().to_string()).collect())
}

fn is_int_column(name: &str) -> bool {
    matches!(name, "KPER" | "KSTP" | "NULL")
}

/// One CSV field: an empty field is NaN for numbers and -1 for integers, as numpy's
/// `genfromtxt` fills them.
fn field(f: &str, int: bool) -> io::Result<f64> {
    let f = f.trim();
    if f.is_empty() {
        return Ok(if int { -1.0 } else { f64::NAN });
    }
    let v = if int {
        f.parse::<i64>().map(|v| v as f64).ok()
    } else {
        f.parse::<f64>().ok()
    };
    v.ok_or_else(|| bad(format!("cannot read {f:?} as a number")))
}
