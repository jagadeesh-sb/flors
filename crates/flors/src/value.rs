//! Values a user can give a package variable, and how each is written in MODFLOW 6 text input.
use std::fmt::Write;
use std::path::PathBuf;

/// One token in a record or list row.
#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    /// A whole number, e.g. a reach number.
    Int(i64),
    /// A real number, written so MODFLOW 6 reads back the same bits.
    Num(f64),
    /// A word: keyword, name, file name or time-series name.
    Str(String),
    /// Zero-based cell id (layer, row, col) or (layer, cell2d) or (node); written one-based.
    Cell(Vec<usize>),
}

impl From<i64> for Tok {
    fn from(v: i64) -> Self {
        Tok::Int(v)
    }
}
impl From<i32> for Tok {
    fn from(v: i32) -> Self {
        Tok::Int(v as i64)
    }
}
impl From<usize> for Tok {
    fn from(v: usize) -> Self {
        Tok::Int(v as i64)
    }
}
impl From<f64> for Tok {
    fn from(v: f64) -> Self {
        Tok::Num(v)
    }
}
impl From<&str> for Tok {
    fn from(v: &str) -> Self {
        Tok::Str(v.to_string())
    }
}
impl From<String> for Tok {
    fn from(v: String) -> Self {
        Tok::Str(v)
    }
}

impl Tok {
    /// The token as a number, when it is one.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Tok::Int(i) => Some(*i as f64),
            Tok::Num(x) => Some(*x),
            _ => None,
        }
    }

    /// The token as text, when it is a word.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Tok::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// A file named in the input but kept outside the package file (OPEN/CLOSE data, or a file
/// a package reads such as heads from another run).
#[derive(Debug, Clone)]
pub struct ExtFile {
    /// Name as written in the input, relative to the simulation folder.
    pub fname: String,
    /// Where flors read it from, so writing can copy it; `None` when there is nothing to copy.
    pub source: Option<PathBuf>,
}

// Where a file was read from is bookkeeping, not model content: two loads of the same model
// from different folders must compare equal.
impl PartialEq for ExtFile {
    fn eq(&self, other: &Self) -> bool {
        self.fname == other.fname
    }
}

/// An array read with OPEN/CLOSE: the file is copied on write, the values are kept for reading.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtArray {
    /// The data file.
    pub file: ExtFile,
    /// FACTOR on the control record, when given.
    pub factor: Option<f64>,
    /// `(BINARY)`: the file holds MODFLOW 6 binary array records.
    pub binary: bool,
    /// IPRN on the control record, when given.
    pub iprn: Option<i64>,
    /// The values MODFLOW 6 sees, FACTOR applied.
    pub data: Array,
}

/// A grid array: one constant or one value per cell, optionally given per layer.
#[derive(Debug, Clone, PartialEq)]
pub enum Array {
    /// CONSTANT real value.
    Const(f64),
    /// CONSTANT whole value.
    ConstInt(i64),
    /// One real value per cell.
    Values(Vec<f64>),
    /// One whole value per cell.
    Ints(Vec<i64>),
    /// One array per layer (LAYERED).
    Layered(Vec<Array>),
    /// Data kept in its own file.
    External(Box<ExtArray>),
}

impl Array {
    /// The values as numbers, `n` in total; constants are repeated, layers share `n` evenly.
    pub fn values(&self, n: usize) -> Vec<f64> {
        match self {
            Array::Const(v) => vec![*v; n],
            Array::ConstInt(v) => vec![*v as f64; n],
            Array::Values(vs) => vs.clone(),
            Array::Ints(vs) => vs.iter().map(|v| *v as f64).collect(),
            Array::Layered(ls) => {
                let per = n / ls.len().max(1);
                ls.iter().flat_map(|l| l.values(per)).collect()
            }
            Array::External(e) => e.data.values(n),
        }
    }
}

/// What a variable holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A keyword option that is on or off.
    Flag(bool),
    /// A whole number.
    Int(i64),
    /// A real number.
    Num(f64),
    /// A word or file name.
    Str(String),
    /// A grid array.
    Array(Array),
    /// One record, written as its tokens in order (e.g. HEAD FILEOUT m.hds).
    Record(Vec<Tok>),
    /// Several records or list rows, one per line.
    Rows(Vec<Vec<Tok>>),
}

/// Numbers are written so Fortran reads them back exactly: shortest round-trip form.
pub fn num(v: f64) -> String {
    let a = v.abs();
    if v == 0.0 {
        // The sign of zero survives, so a loaded -0.0 is written back as -0.0.
        if v.is_sign_negative() { "-0.0" } else { "0.0" }.into()
    } else if !(1e-4..1e8).contains(&a) {
        format!("{v:e}")
    } else {
        format!("{v:?}")
    }
}

/// One token as MODFLOW 6 text; words that would split are quoted.
pub fn tok(t: &Tok) -> String {
    match t {
        Tok::Int(i) => i.to_string(),
        Tok::Num(f) => num(*f),
        // The no-cell id `0 0 0` must stay three words; quoted, MODFLOW 6 would read one.
        Tok::Str(s) if s.split(' ').all(|p| p == "0") => s.clone(),
        Tok::Str(s) => quote(s),
        Tok::Cell(c) => c
            .iter()
            .map(|i| (i + 1).to_string())
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Quote a word when MODFLOW 6 would otherwise split it (blank, comma, tab) or skip it.
pub fn quote(s: &str) -> String {
    if s.is_empty() || s.contains([' ', ',', '\t']) {
        if s.contains('\'') {
            format!("\"{s}\"")
        } else {
            format!("'{s}'")
        }
    } else {
        s.to_string()
    }
}

/// A row of tokens joined by single blanks.
pub fn row(ts: &[Tok]) -> String {
    ts.iter().map(tok).collect::<Vec<_>>().join(" ")
}

/// Write one array body (CONSTANT, INTERNAL or OPEN/CLOSE), 10 values per line, for arrays
/// MODFLOW 6 reads in one go (DISV and DISU grids).
pub fn write_array_body(out: &mut String, a: &Array) {
    write_array_rows(out, a, usize::MAX);
}

fn write_values(out: &mut String, words: Vec<String>, width: usize) {
    for grid_row in words.chunks(width.max(1)) {
        for line in grid_row.chunks(10) {
            out.push_str("     ");
            for w in line {
                out.push(' ');
                out.push_str(w);
            }
            out.push('\n');
        }
    }
}

/// Write one array body with every `width` values starting a new line. MODFLOW 6 reads a
/// structured grid one row per Fortran read, and each read starts on a new line, so `width`
/// must be NCOL there; `usize::MAX` when there is no row structure, 1 when it is unknown.
pub fn write_array_rows(out: &mut String, a: &Array, width: usize) {
    match a {
        Array::Const(v) => writeln!(out, "    CONSTANT  {}", num(*v)).unwrap(),
        Array::ConstInt(v) => writeln!(out, "    CONSTANT  {v}").unwrap(),
        Array::Values(vs) => {
            out.push_str("    INTERNAL  FACTOR  1.0\n");
            write_values(out, vs.iter().map(|v| num(*v)).collect(), width);
        }
        Array::Ints(vs) => {
            out.push_str("    INTERNAL  FACTOR  1\n");
            write_values(out, vs.iter().map(|v| v.to_string()).collect(), width);
        }
        Array::Layered(layers) => layers.iter().for_each(|l| write_array_rows(out, l, width)),
        Array::External(e) => {
            write!(out, "    OPEN/CLOSE  {}", quote(&e.file.fname)).unwrap();
            match (e.factor, &e.data) {
                // Integer arrays read FACTOR as an integer.
                (Some(f), Array::Ints(_) | Array::ConstInt(_)) => {
                    write!(out, "  FACTOR  {}", f as i64).unwrap()
                }
                (Some(f), _) => write!(out, "  FACTOR  {}", num(f)).unwrap(),
                (None, _) => {}
            }
            if e.binary {
                out.push_str("  (BINARY)");
            }
            if let Some(i) = e.iprn {
                write!(out, "  IPRN  {i}").unwrap();
            }
            out.push('\n');
        }
    }
}
