//! Output files read with the flors readers and reduced to series, record by record, by
//! the rules in `scripts/golden_summary.py`; the module doc there defines each kind.
use super::fnv;
use flors::output::BudgetData;
use flors::{CellBudgetFile, GrbFile, HeadFile, ObsFile};
use std::io;
use std::path::Path;

/// One decoded record: its series, the words hashed, and the float values compared.
pub struct Rec {
    /// Series name.
    pub name: String,
    /// Shape of the whole series when the kind fixes it; None for budgets.
    pub shape: Option<Vec<usize>>,
    /// Words hashed, integers included.
    pub words: Vec<u64>,
    /// Float values, in order.
    pub floats: Vec<f64>,
    /// Entries a budget record adds to the series' second dimension.
    pub rows: usize,
}

/// An opened output file whose records are decoded one at a time.
pub enum Reader {
    /// Dependent-variable file: one record per time.
    Head(HeadFile),
    /// Cell budget file: one record per budget record.
    Budget(CellBudgetFile),
    /// Binary grid file: one record per numeric variable.
    Grb(GrbFile, Vec<usize>),
    /// Observation or CSV table: one record.
    Table(ObsFile),
}

/// Which reader a file needs, by the rules of `classify` in `golden_summary.py`.
pub fn classify(path: &Path) -> String {
    let b = std::fs::read(path).unwrap_or_default();
    let printable = |s: &[u8]| !s.is_empty() && s.iter().all(|c| (32..=126).contains(c));
    let kind = if b.starts_with(b"cont ") {
        "obs"
    } else if b.starts_with(b"GRID ") {
        "grb"
    } else if b.len() >= 52 && head_tiles(&b) {
        "head"
    } else if b.len() >= 36 && !printable(&b[..8]) && printable(&b[8..24]) {
        // Binary kstp and kper, then the budget term's name: text files are not budgets.
        "budget"
    } else if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
    {
        "csv"
    } else {
        "raw"
    };
    kind.into()
}

/// Every record of a dependent-variable file has the same label and the records fill it.
fn head_tiles(b: &[u8]) -> bool {
    let (mut pos, mut text) = (0usize, None::<&[u8]>);
    let i32_at = |p: usize| i32::from_le_bytes(b[p..p + 4].try_into().unwrap());
    while pos < b.len() {
        if pos + 52 > b.len() {
            return false;
        }
        let t = &b[pos + 24..pos + 40];
        let (ncol, nrow, ilay) = (i32_at(pos + 40), i32_at(pos + 44), i32_at(pos + 48));
        if !t.iter().all(|c| (32..=126).contains(c)) || ncol <= 0 || nrow <= 0 || ilay <= 0 {
            return false;
        }
        let trimmed = std::str::from_utf8(t).unwrap_or("").trim().as_bytes();
        if text.is_some_and(|x| x != trimmed) {
            return false;
        }
        text = Some(trimmed);
        pos += 52 + 8 * ncol as usize * nrow as usize;
    }
    pos == b.len()
}

impl Reader {
    /// Open `path` as `kind`; None for raw files.
    pub fn open(path: &Path, kind: &str) -> io::Result<Option<Reader>> {
        Ok(Some(match kind {
            "head" => Reader::Head(HeadFile::open(path)?),
            "budget" => Reader::Budget(CellBudgetFile::open(path)?),
            "grb" => {
                let g = GrbFile::open(path)?;
                let keep = (0..g.entries.len())
                    .filter(|&i| !matches!(g.entries[i].value, flors::output::GrbValue::Text(_)))
                    .collect();
                Reader::Grb(g, keep)
            }
            "obs" => Reader::Table(ObsFile::read_binary(path)?),
            "csv" => Reader::Table(ObsFile::read_csv(path)?),
            _ => return Ok(None),
        }))
    }

    /// Number of records.
    pub fn len(&self) -> usize {
        match self {
            Reader::Head(h) => h.times().len(),
            Reader::Budget(c) => c.len(),
            Reader::Grb(_, keep) => keep.len(),
            Reader::Table(_) => 1,
        }
    }

    /// Decode record `i`.
    pub fn record(&self, i: usize) -> io::Result<Rec> {
        match self {
            Reader::Head(h) => {
                let r = h.get_data_totim(h.times()[i])?;
                let shape = vec![h.times().len(), h.nlay(), h.nrow(), h.ncol()];
                let words = r.data.iter().map(|&x| fnv::float_word(x)).collect();
                let name = h.headers()[0].text.trim().to_string();
                Ok(rec(name, Some(shape), words, r.data))
            }
            Reader::Budget(c) => budget_record(c, i),
            Reader::Grb(g, keep) => Ok(grb_record(&g.entries[keep[i]])),
            Reader::Table(t) => {
                let floats: Vec<f64> = t.data.iter().flatten().copied().collect();
                let words = floats.iter().map(|&x| fnv::float_word(x)).collect();
                let shape = vec![t.data.len(), t.columns.len()];
                Ok(rec("table".into(), Some(shape), words, floats))
            }
        }
    }
}

fn rec(name: String, shape: Option<Vec<usize>>, words: Vec<u64>, floats: Vec<f64>) -> Rec {
    let rows = floats.len();
    Rec {
        name,
        shape,
        words,
        floats,
        rows,
    }
}

fn budget_record(c: &CellBudgetFile, i: usize) -> io::Result<Rec> {
    let h = &c.headers()[i];
    let name = [&h.text, &h.modelnam, &h.paknam, &h.modelnam2, &h.paknam2]
        .map(|s| s.trim())
        .join("|");
    match c.get_record(i)? {
        BudgetData::Array(v) => {
            let words = v.iter().map(|&x| fnv::float_word(x)).collect();
            Ok(rec(name, None, words, v))
        }
        BudgetData::List(d) => {
            let n = d.node.len();
            let (mut words, mut floats) = (Vec::new(), Vec::new());
            // Entry by entry, in the column order of FloPy's record array.
            for k in 0..n {
                words.push(fnv::int_word(d.node[k].into()));
                words.push(fnv::int_word(d.node2[k].into()));
                let start = floats.len();
                floats.push(d.q[k]);
                floats.extend(d.aux.iter().map(|a| a[k]));
                words.extend(floats[start..].iter().map(|&x| fnv::float_word(x)));
            }
            Ok(Rec {
                name,
                shape: None,
                words,
                floats,
                rows: n,
            })
        }
    }
}

fn grb_record(e: &flors::output::GrbEntry) -> Rec {
    use flors::output::GrbValue as G;
    let (words, floats): (Vec<u64>, Vec<f64>) = match &e.value {
        G::Int(i) => (vec![fnv::int_word((*i).into())], vec![*i as f64]),
        G::Double(x) => (vec![fnv::float_word(*x)], vec![*x]),
        G::Ints(v) => (
            v.iter().map(|&i| fnv::int_word(i.into())).collect(),
            v.iter().map(|&i| i as f64).collect(),
        ),
        G::Doubles(v) => (v.iter().map(|&x| fnv::float_word(x)).collect(), v.clone()),
        G::Text(_) => (Vec::new(), Vec::new()),
    };
    let n = floats.len();
    rec(e.key.clone(), Some(vec![n]), words, floats)
}

/// Hash, statistics and record count of one series.
#[derive(Debug, Clone)]
pub struct Series {
    /// Series name.
    pub name: String,
    /// Word hash.
    pub hash: u64,
    /// Words hashed.
    pub words: usize,
    /// Shape as golden.py stores it.
    pub shape: Vec<usize>,
    /// Smallest and largest non-NaN value.
    pub min: f64,
    /// Largest non-NaN value.
    pub max: f64,
    /// Records folded in.
    nrec: usize,
    rows: usize,
}

impl Series {
    /// An empty series.
    pub fn new(name: &str) -> Self {
        Series {
            name: name.into(),
            hash: fnv::BASIS,
            words: 0,
            shape: Vec::new(),
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            nrec: 0,
            rows: 0,
        }
    }

    /// Fold one record in.
    pub fn add(&mut self, r: &Rec) {
        self.hash = r.words.iter().fold(self.hash, |h, &w| fnv::word(h, w));
        self.words += r.words.len();
        self.nrec += 1;
        self.rows += r.rows;
        for &x in r.floats.iter().filter(|x| !x.is_nan()) {
            self.min = self.min.min(x);
            self.max = self.max.max(x);
        }
        self.shape = r.shape.clone().unwrap_or(vec![self.nrec, self.rows]);
    }
}

/// Every series of a file, in order of first appearance.
pub fn summarize(path: &Path, kind: &str) -> io::Result<Vec<Series>> {
    let Some(r) = Reader::open(path, kind)? else {
        return Ok(Vec::new());
    };
    let mut out: Vec<Series> = Vec::new();
    for i in 0..r.len() {
        let rec = r.record(i)?;
        let pos = match out.iter().position(|s| s.name == rec.name) {
            Some(p) => p,
            None => {
                out.push(Series::new(&rec.name));
                out.len() - 1
            }
        };
        out[pos].add(&rec);
    }
    Ok(out)
}
