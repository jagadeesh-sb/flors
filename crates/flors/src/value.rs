//! Values a user can give a package variable, and how each is written in MODFLOW 6 text input.
use std::fmt::Write;

/// One token in a record or list row.
#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Int(i64),
    Num(f64),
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

/// A grid array: one constant or one value per cell, optionally given per layer.
#[derive(Debug, Clone, PartialEq)]
pub enum Array {
    Const(f64),
    ConstInt(i64),
    Values(Vec<f64>),
    Ints(Vec<i64>),
    Layered(Vec<Array>),
}

/// What a variable holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Flag(bool),
    Int(i64),
    Num(f64),
    Str(String),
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
        "0.0".into()
    } else if !(1e-4..1e8).contains(&a) {
        format!("{v:e}")
    } else {
        format!("{v:?}")
    }
}

pub fn tok(t: &Tok) -> String {
    match t {
        Tok::Int(i) => i.to_string(),
        Tok::Num(f) => num(*f),
        Tok::Str(s) if s.contains(char::is_whitespace) => format!("'{s}'"),
        Tok::Str(s) => s.clone(),
        Tok::Cell(c) => c
            .iter()
            .map(|i| (i + 1).to_string())
            .collect::<Vec<_>>()
            .join(" "),
    }
}

pub fn row(ts: &[Tok]) -> String {
    ts.iter().map(tok).collect::<Vec<_>>().join(" ")
}

/// Write one array body (CONSTANT or INTERNAL), 10 values per line.
pub fn write_array_body(out: &mut String, a: &Array) {
    match a {
        Array::Const(v) => writeln!(out, "    CONSTANT  {}", num(*v)).unwrap(),
        Array::ConstInt(v) => writeln!(out, "    CONSTANT  {v}").unwrap(),
        Array::Values(vs) => {
            out.push_str("    INTERNAL  FACTOR  1.0\n");
            for chunk in vs.chunks(10) {
                out.push_str("     ");
                for v in chunk {
                    out.push(' ');
                    out.push_str(&num(*v));
                }
                out.push('\n');
            }
        }
        Array::Ints(vs) => {
            out.push_str("    INTERNAL  FACTOR  1\n");
            for chunk in vs.chunks(10) {
                out.push_str("     ");
                for v in chunk {
                    write!(out, " {v}").unwrap();
                }
                out.push('\n');
            }
        }
        Array::Layered(layers) => layers.iter().for_each(|l| write_array_body(out, l)),
    }
}
