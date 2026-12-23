//! Dependent-variable files: head, concentration, temperature, water content and any other
//! array MODFLOW 6 saves layer by layer (FloPy's `HeadFile`).
//!
//! Each record is one layer: a 52-byte header (kstp, kper, pertim, totim, 16-character
//! text, ncol, nrow, ilay) then ncol * nrow doubles. DIS grids write (ncol, nrow) per layer,
//! DISV grids write (ncpl, 1) per layer and DISU grids write (nodes, 1) once with ilay 1.
use super::bytes::{bad, f64s, missing, read_file, Cursor};
use std::io;
use std::path::Path;

/// One saved array at one time: all layers, in (layer, row, col) order.
#[derive(Debug, Clone)]
pub struct Record {
    /// Time step, one-based.
    pub kstp: i32,
    /// Stress period, one-based.
    pub kper: i32,
    /// Time within the stress period.
    pub pertim: f64,
    /// Total simulation time.
    pub totim: f64,
    /// Label such as `HEAD`.
    pub text: String,
    /// Layers (1 for DISU).
    pub nlay: usize,
    /// Rows (1 for DISV and DISU).
    pub nrow: usize,
    /// Values per row (ncpl for DISV, nodes for DISU).
    pub ncol: usize,
    /// Values; NaN where a layer was not saved.
    pub data: Vec<f64>,
}

impl Record {
    /// Value at zero-based (layer, row, col).
    pub fn get(&self, lay: usize, row: usize, col: usize) -> f64 {
        self.data[(lay * self.nrow + row) * self.ncol + col]
    }
}

/// Every time's array in a dependent-variable file, oldest first.
pub fn read_heads(path: impl AsRef<Path>) -> io::Result<Vec<Record>> {
    let f = HeadFile::open(path)?;
    f.times().iter().map(|&t| f.get_data_totim(t)).collect()
}

/// The header of one saved layer.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerHeader {
    /// Time step, one-based as written by MODFLOW 6.
    pub kstp: i32,
    /// Stress period, one-based as written by MODFLOW 6.
    pub kper: i32,
    /// Time within the stress period.
    pub pertim: f64,
    /// Total simulation time.
    pub totim: f64,
    /// Label such as `HEAD` or `CONCENTRATION`, blanks removed.
    pub text: String,
    /// Values per row in this record.
    pub ncol: usize,
    /// Rows in this record.
    pub nrow: usize,
    /// Layer number, one-based.
    pub ilay: usize,
}

/// A dependent-variable file indexed in memory; values are decoded when asked for.
#[derive(Debug, Clone)]
pub struct HeadFile {
    bytes: Vec<u8>,
    headers: Vec<LayerHeader>,
    offsets: Vec<usize>,
    times: Vec<f64>,
    kstpkper: Vec<(i32, i32)>,
    nlay: usize,
    nrow: usize,
    ncol: usize,
}

impl HeadFile {
    /// Read and index a file. Unlike FloPy no `text` argument is needed: every record is
    /// kept and its label is in [`LayerHeader::text`]. Only double precision is read,
    /// because MODFLOW 6 never writes single precision arrays.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::from_bytes(read_file(path.as_ref())?)
    }

    /// Index a file already in memory.
    pub fn from_bytes(bytes: Vec<u8>) -> io::Result<Self> {
        let mut c = Cursor::new(&bytes);
        let (mut headers, mut offsets) = (Vec::new(), Vec::new());
        let (mut times, mut kstpkper) = (Vec::<f64>::new(), Vec::new());
        while !c.at_end() {
            let h = LayerHeader {
                kstp: c.i32()?,
                kper: c.i32()?,
                pertim: c.f64()?,
                totim: c.f64()?,
                text: c.text(16)?,
                ncol: dim(c.i32()?, "ncol")?,
                nrow: dim(c.i32()?, "nrow")?,
                ilay: dim(c.i32()?, "ilay")?,
            };
            if h.ilay == 0 {
                return Err(bad("layer number 0 in header"));
            }
            if !h.text.bytes().all(|b| (32..=126).contains(&b)) {
                return Err(bad(
                    "record text is not ASCII: not a double precision array file",
                ));
            }
            // FloPy keeps a time once per run of layers that share it.
            if times.last() != Some(&h.totim) {
                times.push(h.totim);
                kstpkper.push((h.kstp, h.kper));
            }
            offsets.push(c.pos);
            // A corrupt header can claim more bytes than usize holds.
            let size = h.ncol.checked_mul(h.nrow).and_then(|n| n.checked_mul(8));
            c.skip(size.ok_or_else(|| bad("record size in header overflows"))?)?;
            headers.push(h);
        }
        let first = headers.first().ok_or_else(|| bad("no records"))?;
        let (nrow, ncol) = (first.nrow, first.ncol);
        let nlay = headers.iter().map(|h| h.ilay).max().unwrap_or(0);
        Ok(HeadFile {
            bytes,
            headers,
            offsets,
            times,
            kstpkper,
            nlay,
            nrow,
            ncol,
        })
    }

    /// Number of layer records in the file.
    pub fn len(&self) -> usize {
        self.headers.len()
    }

    /// True when the file holds no records (never, since empty files are refused).
    pub fn is_empty(&self) -> bool {
        self.headers.is_empty()
    }

    /// Every layer header, in file order.
    pub fn headers(&self) -> &[LayerHeader] {
        &self.headers
    }

    /// Highest layer number in the file.
    pub fn nlay(&self) -> usize {
        self.nlay
    }

    /// Rows in the first record (1 for DISV and DISU).
    pub fn nrow(&self) -> usize {
        self.nrow
    }

    /// Values per row in the first record (ncpl for DISV, nodes for DISU).
    pub fn ncol(&self) -> usize {
        self.ncol
    }

    /// Distinct simulation times, in file order.
    pub fn times(&self) -> &[f64] {
        &self.times
    }

    /// (kstp, kper) of each time, zero-based like FloPy's `get_kstpkper`.
    pub fn kstpkper(&self) -> Vec<(i32, i32)> {
        self.kstpkper.iter().map(|&(s, p)| (s - 1, p - 1)).collect()
    }

    /// Values of one layer record, in row-major order.
    pub fn record_values(&self, idx: usize) -> Option<Vec<f64>> {
        let h = self.headers.get(idx)?;
        Some(f64s(&self.bytes, self.offsets[idx], h.ncol * h.nrow))
    }

    /// The full array at a simulation time (exact match, as FloPy). Layers missing from the
    /// file are NaN.
    pub fn get_data_totim(&self, totim: f64) -> io::Result<Record> {
        let idx: Vec<usize> = (0..self.len())
            .filter(|&i| self.headers[i].totim == totim)
            .collect();
        let h = match idx.first() {
            Some(&i) if totim >= 0.0 => &self.headers[i],
            _ => return Err(missing(format!("totim value ({totim}) not found in file"))),
        };
        let per = h.nrow * h.ncol;
        let mut data = vec![f64::NAN; self.nlay * per];
        for &i in &idx {
            let l = &self.headers[i];
            let vals = f64s(&self.bytes, self.offsets[i], (l.nrow * l.ncol).min(per));
            let at = (l.ilay - 1) * per;
            data[at..at + vals.len()].copy_from_slice(&vals);
        }
        Ok(Record {
            kstp: h.kstp,
            kper: h.kper,
            pertim: h.pertim,
            totim: h.totim,
            text: h.text.clone(),
            nlay: self.nlay,
            nrow: h.nrow,
            ncol: h.ncol,
            data,
        })
    }

    /// The array for a zero-based (kstp, kper).
    pub fn get_data_kstpkper(&self, kstp: i32, kper: i32) -> io::Result<Record> {
        let h = self
            .headers
            .iter()
            .find(|h| h.kstp == kstp + 1 && h.kper == kper + 1)
            .ok_or_else(|| missing(format!("kstpkper not found: ({kstp}, {kper})")))?;
        self.get_data_totim(h.totim)
    }

    /// The array at the time of layer record `idx` (FloPy's `get_data(idx=...)`).
    pub fn get_data_idx(&self, idx: usize) -> io::Result<Record> {
        let h = self
            .headers
            .get(idx)
            .ok_or_else(|| missing(format!("record {idx} not in file")))?;
        self.get_data_totim(h.totim)
    }

    /// The array at the last time in the file.
    pub fn get_data_last(&self) -> io::Result<Record> {
        self.get_data_totim(*self.times.last().unwrap())
    }

    /// Every time's array; values equal to `nodata` become NaN (FloPy's default is -9999).
    pub fn get_alldata(&self, nodata: f64) -> io::Result<Vec<Record>> {
        let mut out = Vec::with_capacity(self.times.len());
        for &t in &self.times {
            let mut r = self.get_data_totim(t)?;
            r.data
                .iter_mut()
                .filter(|v| **v == nodata)
                .for_each(|v| *v = f64::NAN);
            out.push(r);
        }
        Ok(out)
    }

    /// Time series at zero-based (layer, row, col) cells: one row per time holding totim then
    /// one value per cell, NaN where a time has no record for that layer. DISV cells are
    /// (layer, 0, cell) and DISU cells (0, 0, node), as FloPy accepts without a model grid.
    pub fn get_ts(&self, cells: &[(usize, usize, usize)]) -> io::Result<Vec<Vec<f64>>> {
        for &(k, i, j) in cells {
            if k >= self.nlay || i >= self.nrow || j >= self.ncol {
                return Err(missing(format!("cell ({k}, {i}, {j}) out of range")));
            }
        }
        let mut out: Vec<Vec<f64>> = self
            .times
            .iter()
            .map(|&t| {
                let mut row = vec![f64::NAN; cells.len() + 1];
                row[0] = t;
                row
            })
            .collect();
        for (s, &(k, i, j)) in cells.iter().enumerate() {
            for (n, h) in self.headers.iter().enumerate() {
                if h.ilay != k + 1 {
                    continue;
                }
                let cell = i * self.ncol + j;
                if cell >= h.nrow * h.ncol {
                    continue;
                }
                let v = f64s(&self.bytes, self.offsets[n] + 8 * cell, 1)[0];
                for row in out.iter_mut().filter(|r| r[0] == h.totim) {
                    row[s + 1] = v;
                }
            }
        }
        Ok(out)
    }
}

fn dim(v: i32, name: &str) -> io::Result<usize> {
    usize::try_from(v).map_err(|_| bad(format!("negative {name} ({v}) in header")))
}
