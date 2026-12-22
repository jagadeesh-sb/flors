//! Cell-by-cell budget files (FloPy's `CellBudgetFile`).
//!
//! MODFLOW 6 writes two record kinds, both in the compact form (negative nlay):
//! - imeth 1 (`ubdsv1`): a full array, e.g. FLOW-JA-FACE (nja values) or STO-SS;
//! - imeth 6 (`ubdsv06`): a list of (node, node2, q, aux...) with model and package names.
//!
//! No other imeth appears in MODFLOW 6 6.8.2 source, so others are refused as invalid data.
use super::bytes::{bad, f64s, read_file, Cursor};
use std::io;
use std::path::Path;

/// The header of one budget record; text fields have blanks removed.
#[derive(Debug, Clone, PartialEq)]
pub struct BudgetHeader {
    /// Time step, one-based.
    pub kstp: i32,
    /// Stress period, one-based.
    pub kper: i32,
    /// Budget term such as `FLOW-JA-FACE` or `WEL`.
    pub text: String,
    /// Columns (nja for FLOW-JA-FACE, ncpl for DISV, nodes for DISU).
    pub ncol: i32,
    /// Rows.
    pub nrow: i32,
    /// Layers as written: negative marks the compact format MODFLOW 6 always uses.
    pub nlay: i32,
    /// 1 for an array record, 6 for a list record.
    pub imeth: i32,
    /// Time step length.
    pub delt: f64,
    /// Time within the stress period.
    pub pertim: f64,
    /// Total simulation time.
    pub totim: f64,
    /// Model the flow belongs to (empty for imeth 1).
    pub modelnam: String,
    /// Package the flow belongs to (empty for imeth 1).
    pub paknam: String,
    /// Model on the other side.
    pub modelnam2: String,
    /// Package on the other side.
    pub paknam2: String,
}

/// The values of one list (imeth 6) record.
#[derive(Debug, Clone, PartialEq)]
pub struct ListData {
    /// Auxiliary column names, blanks removed (e.g. `qx`, `sat`).
    pub aux_names: Vec<String>,
    /// One-based node of each entry.
    pub node: Vec<i32>,
    /// One-based second node (or package feature) of each entry.
    pub node2: Vec<i32>,
    /// Flow of each entry.
    pub q: Vec<f64>,
    /// Auxiliary values, one vector per name.
    pub aux: Vec<Vec<f64>>,
}

impl ListData {
    /// Column `q` or an auxiliary column by name.
    pub fn column(&self, name: &str) -> Option<&[f64]> {
        if name == "q" {
            return Some(&self.q);
        }
        let i = self.aux_names.iter().position(|n| n == name)?;
        Some(&self.aux[i])
    }
}

/// The values of one budget record.
#[derive(Debug, Clone, PartialEq)]
pub enum BudgetData {
    /// imeth 1: |nlay| * nrow * ncol values in layer, row, column order.
    Array(Vec<f64>),
    /// imeth 6: list entries.
    List(ListData),
}

/// A budget file indexed in memory.
#[derive(Debug, Clone)]
pub struct CellBudgetFile {
    pub(crate) bytes: Vec<u8>,
    pub(crate) headers: Vec<BudgetHeader>,
    // Blank-padded text and package names: FloPy matches names as substrings of these.
    pub(crate) raw: Vec<[String; 3]>,
    pub(crate) offsets: Vec<usize>,
    pub(crate) times: Vec<f64>,
    pub(crate) kstpkper: Vec<(i32, i32)>,
    pub(crate) textlist: Vec<String>,
    pub(crate) paknam: Vec<String>,
    pub(crate) paknam2: Vec<String>,
    pub(crate) shape: (usize, usize, usize),
}

impl CellBudgetFile {
    /// Read and index a budget file. Only double precision is read: MODFLOW 6 writes nothing
    /// else, and FloPy's own MODFLOW 6 output helper opens budgets as double.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::from_bytes(read_file(path.as_ref())?)
    }

    /// Index a budget file already in memory.
    pub fn from_bytes(bytes: Vec<u8>) -> io::Result<Self> {
        let mut f = CellBudgetFile {
            bytes: Vec::new(),
            headers: Vec::new(),
            raw: Vec::new(),
            offsets: Vec::new(),
            times: Vec::new(),
            kstpkper: Vec::new(),
            textlist: Vec::new(),
            paknam: Vec::new(),
            paknam2: Vec::new(),
            shape: (0, 0, 0),
        };
        let mut c = Cursor::new(&bytes);
        while !c.at_end() {
            let (h, raw) = read_header(&mut c)?;
            if h.totim >= 0.0 && !f.times.contains(&h.totim) {
                f.times.push(h.totim);
            }
            push_unique(&mut f.kstpkper, (h.kstp, h.kper));
            push_unique(&mut f.textlist, raw[0].clone());
            push_unique(&mut f.paknam, raw[1].clone());
            push_unique(&mut f.paknam2, raw[2].clone());
            // FLOW-JA-FACE is sized by connections, so FloPy takes the grid from another term.
            if f.shape.2 == 0 && h.text != "FLOW-JA-FACE" {
                f.shape = (h.nlay.unsigned_abs() as usize, dim(h.nrow)?, dim(h.ncol)?);
            }
            f.offsets.push(c.pos);
            skip_data(&mut c, &h)?;
            f.headers.push(h);
            f.raw.push(raw);
        }
        f.bytes = bytes;
        Ok(f)
    }

    /// Number of records.
    pub fn len(&self) -> usize {
        self.headers.len()
    }

    /// True when the file holds no records (never, since empty files are refused).
    pub fn is_empty(&self) -> bool {
        self.headers.is_empty()
    }

    /// Every record header, in file order.
    pub fn headers(&self) -> &[BudgetHeader] {
        &self.headers
    }

    /// Grid shape (nlay, nrow, ncol) from the first record that is not FLOW-JA-FACE:
    /// (nlay, 1, ncpl) for DISV and (1, 1, nodes) for DISU.
    pub fn shape(&self) -> (usize, usize, usize) {
        self.shape
    }

    /// Distinct simulation times, in order of first appearance.
    pub fn times(&self) -> &[f64] {
        &self.times
    }

    /// Distinct (kstp, kper), zero-based like FloPy's `get_kstpkper`.
    pub fn kstpkper(&self) -> Vec<(i32, i32)> {
        self.kstpkper.iter().map(|&(s, p)| (s - 1, p - 1)).collect()
    }

    /// Distinct budget terms in order of first appearance, blanks removed.
    pub fn record_names(&self) -> Vec<String> {
        self.textlist.iter().map(|t| t.trim().to_string()).collect()
    }

    /// Distinct package names (`paknam`, or `paknam2` when `to` is true), blanks removed.
    /// Like FloPy, the empty name of imeth 1 records is included.
    pub fn package_names(&self, to: bool) -> Vec<String> {
        let l = if to { &self.paknam2 } else { &self.paknam };
        l.iter().map(|t| t.trim().to_string()).collect()
    }

    /// Decode record `idx`.
    pub fn get_record(&self, idx: usize) -> io::Result<BudgetData> {
        let h = self
            .headers
            .get(idx)
            .ok_or_else(|| super::bytes::missing(format!("record {idx} not in file")))?;
        let mut c = Cursor::new(&self.bytes);
        c.pos = self.offsets[idx];
        if h.imeth != 6 {
            let n = array_len(h)?;
            return Ok(BudgetData::Array(f64s(&self.bytes, c.pos, n)));
        }
        let naux = aux_count(c.i32()?)?;
        let aux_names = (0..naux)
            .map(|_| c.text(16))
            .collect::<io::Result<Vec<_>>>()?;
        let nlist = count(c.i32()?, "nlist")?;
        let mut d = ListData {
            aux_names,
            node: Vec::with_capacity(nlist),
            node2: Vec::with_capacity(nlist),
            q: Vec::with_capacity(nlist),
            aux: vec![Vec::with_capacity(nlist); naux],
        };
        for _ in 0..nlist {
            d.node.push(c.i32()?);
            d.node2.push(c.i32()?);
            d.q.push(c.f64()?);
            for a in d.aux.iter_mut() {
                a.push(c.f64()?);
            }
        }
        Ok(BudgetData::List(d))
    }
}

fn read_header(c: &mut Cursor) -> io::Result<(BudgetHeader, [String; 3])> {
    let (kstp, kper) = (c.i32()?, c.i32()?);
    let text = c.raw_text(16)?;
    let (ncol, nrow, nlay) = (c.i32()?, c.i32()?, c.i32()?);
    if nrow < 0 || ncol < 0 {
        return Err(bad("negative nrow, ncol"));
    }
    if nlay >= 0 {
        return Err(bad("non-compact budget record: not written by MODFLOW 6"));
    }
    let (imeth, delt, pertim, totim) = (c.i32()?, c.f64()?, c.f64()?, c.f64()?);
    let mut names = [String::new(), String::new(), String::new(), String::new()];
    if imeth == 6 {
        for n in names.iter_mut() {
            *n = c.raw_text(16)?;
        }
    }
    if !text
        .bytes()
        .chain(names[0].bytes())
        .all(|b| (32..=126).contains(&b))
    {
        return Err(bad(
            "record text is not ASCII: not a double precision budget file",
        ));
    }
    let raw = [text.clone(), names[1].clone(), names[3].clone()];
    let [m1, p1, m2, p2] = names.map(|s| s.trim().to_string());
    let h = BudgetHeader {
        kstp,
        kper,
        text: text.trim().to_string(),
        ncol,
        nrow,
        nlay,
        imeth,
        delt,
        pertim,
        totim,
        modelnam: m1,
        paknam: p1,
        modelnam2: m2,
        paknam2: p2,
    };
    Ok((h, raw))
}

fn skip_data(c: &mut Cursor, h: &BudgetHeader) -> io::Result<()> {
    match h.imeth {
        0 | 1 => c.skip(bytes_of(array_len(h)?, 8)?),
        6 => {
            let naux = aux_count(c.i32()?)?;
            c.skip(16 * naux)?;
            let nlist = count(c.i32()?, "nlist")?;
            c.skip(bytes_of(nlist, 16 + 8 * naux)?)
        }
        m => Err(bad(format!("imeth {m} is not written by MODFLOW 6"))),
    }
}

// Sizes come from headers a corrupt file can fill with anything, so products are checked.
fn array_len(h: &BudgetHeader) -> io::Result<usize> {
    let (nrow, ncol) = (dim(h.nrow)?, dim(h.ncol)?);
    (h.nlay.unsigned_abs() as usize)
        .checked_mul(nrow)
        .and_then(|n| n.checked_mul(ncol))
        .ok_or_else(|| bad("array size in header overflows"))
}

fn bytes_of(n: usize, size: usize) -> io::Result<usize> {
    n.checked_mul(size)
        .ok_or_else(|| bad("record size in header overflows"))
}

fn aux_count(nauxp1: i32) -> io::Result<usize> {
    count(nauxp1.saturating_sub(1), "naux")
}

fn count(v: i32, name: &str) -> io::Result<usize> {
    usize::try_from(v).map_err(|_| bad(format!("negative {name} ({v})")))
}

fn dim(v: i32) -> io::Result<usize> {
    count(v, "dimension")
}

fn push_unique<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if !v.contains(&x) {
        v.push(x);
    }
}
