//! Read grid arrays: the name line, then one control record (CONSTANT, INTERNAL or OPEN/CLOSE)
//! per array or per layer, by the rules of MODFLOW 6's `ArrayReaders.f90`.
//!
//! INTERNAL data are kept with FACTOR applied, as MODFLOW 6 sees them, and are written back
//! with FACTOR 1; their IPRN is dropped, since it changes only the listing file. OPEN/CLOSE
//! arrays keep FACTOR, IPRN and (BINARY) and their file.
use super::lex::{lines as text_lines, Line, Word};
use super::typing::{parse_f64, parse_i64};
use super::Ctx;
use crate::dfn::VarSpec;
use crate::package::Error;
use crate::value::{Array, ExtArray, ExtFile, Tok, Value};

const CONTROL: [&str; 3] = ["CONSTANT", "INTERNAL", "OPEN/CLOSE"];

/// Where the array's lines are and how to report a fault in them.
pub(crate) struct Cursor<'a> {
    pub(crate) lines: &'a [Line],
    pub(crate) pos: usize,
    pub(crate) file: &'a str,
}

impl Cursor<'_> {
    fn fail(&self, line: usize, msg: String) -> Error {
        Error::Parse {
            file: self.file.into(),
            line,
            msg,
        }
    }
}

/// Read one array variable. `name_line` is the line naming it; `None` for a just-data array
/// (time-array series), whose control record comes first.
pub(crate) fn read_array(
    v: &VarSpec,
    name_line: Option<&Line>,
    cur: &mut Cursor,
    ctx: &Ctx,
) -> Result<Value, Error> {
    let opts = name_line.map(|l| &l.words[1..]).unwrap_or(&[]);
    let layered = match opts.first().map(Word::upper).as_deref() {
        None => false,
        Some("LAYERED") => true,
        // TIMEARRAYSERIES and NETCDF replace the data with a reference, kept word for word.
        Some(_) => {
            let ts = opts.iter().map(|w| Tok::Str(w.text.clone())).collect();
            return Ok(Value::Record(ts));
        }
    };
    if !layered {
        return Ok(Value::Array(control(v, cur, ctx)?));
    }
    let mut layers = Vec::new();
    while cur
        .lines
        .get(cur.pos)
        .is_some_and(|l| CONTROL.contains(&l.first_upper().as_str()))
    {
        layers.push(control(v, cur, ctx)?);
    }
    if layers.is_empty() {
        let at = name_line.map_or(0, |l| l.no);
        return Err(cur.fail(at, format!("LAYERED array {} has no layers", v.name)));
    }
    Ok(Value::Array(Array::Layered(layers)))
}

struct Options {
    factor: Option<f64>,
    binary: bool,
    iprn: Option<i64>,
}

fn options(words: &[Word], no: usize, cur: &Cursor) -> Result<Options, Error> {
    let mut o = Options {
        factor: None,
        binary: false,
        iprn: None,
    };
    let mut i = 0;
    while i < words.len() {
        let value = words.get(i + 1);
        match (words[i].upper().as_str(), value) {
            ("FACTOR", Some(n)) => o.factor = Some(num(n, false, no, cur)?),
            ("IPRN", Some(n)) => o.iprn = Some(num(n, true, no, cur)? as i64),
            ("(BINARY)", _) => {
                o.binary = true;
                i += 1;
                continue;
            }
            (k, _) => {
                return Err(cur.fail(no, format!("invalid array control option '{k}'")));
            }
        }
        i += 2;
    }
    Ok(o)
}

fn num(w: &Word, int: bool, no: usize, cur: &Cursor) -> Result<f64, Error> {
    let v = if int {
        parse_i64(&w.text).map(|i| i as f64)
    } else {
        parse_f64(&w.text)
    };
    v.ok_or_else(|| {
        let kind = if int { "an integer" } else { "a number" };
        cur.fail(no, format!("'{}' is not {kind}", w.text))
    })
}

/// Values of one word: a number, or Fortran's repeat form `r*value`.
fn expand(w: &Word, int: bool, no: usize, cur: &Cursor, out: &mut Vec<f64>) -> Result<(), Error> {
    if let Some((r, v)) = w.text.split_once('*') {
        let r = parse_i64(r).filter(|r| *r > 0);
        let r = r.ok_or_else(|| cur.fail(no, format!("bad repeat count in '{}'", w.text)))?;
        let v = num(&Word { text: v.into() }, int, no, cur)?;
        out.extend(std::iter::repeat_n(v, r as usize));
        return Ok(());
    }
    out.push(num(w, int, no, cur)?);
    Ok(())
}

fn starts_numeric(l: &Line) -> bool {
    let w = &l.words[0].text;
    let v = w.split_once('*').map_or(w.as_str(), |(_, v)| v);
    parse_f64(v).is_some()
}

fn build(vals: Vec<f64>, int: bool, factor: f64) -> Array {
    if int {
        Array::Ints(vals.iter().map(|v| *v as i64 * factor as i64).collect())
    } else {
        Array::Values(vals.iter().map(|v| v * factor).collect())
    }
}

/// One control record and its data.
fn control(v: &VarSpec, cur: &mut Cursor, ctx: &Ctx) -> Result<Array, Error> {
    let last = cur.lines.last().map_or(0, |l| l.no);
    let Some(l) = cur.lines.get(cur.pos) else {
        return Err(cur.fail(last, format!("array {} has no control record", v.name)));
    };
    cur.pos += 1;
    let int = v.kind == "integer";
    let key = l.first_upper();
    match key.as_str() {
        "CONSTANT" => {
            let w = l
                .words
                .get(1)
                .ok_or_else(|| cur.fail(l.no, format!("CONSTANT for {} has no value", v.name)))?;
            let x = num(w, int, l.no, cur)?;
            Ok(if int {
                Array::ConstInt(x as i64)
            } else {
                Array::Const(x)
            })
        }
        "INTERNAL" => {
            let o = options(&l.words[1..], l.no, cur)?;
            let mut vals = Vec::new();
            while let Some(d) = cur.lines.get(cur.pos).filter(|d| starts_numeric(d)) {
                for w in &d.words {
                    expand(w, int, d.no, cur, &mut vals)?;
                }
                cur.pos += 1;
            }
            // MODFLOW 6 treats FACTOR 0 as 1.
            let f = o.factor.filter(|f| *f != 0.0).unwrap_or(1.0);
            Ok(build(vals, int, f))
        }
        "OPEN/CLOSE" => {
            let fname = l.words.get(1).ok_or_else(|| {
                cur.fail(l.no, format!("OPEN/CLOSE for {} has no file name", v.name))
            })?;
            let o = options(&l.words[2..], l.no, cur)?;
            let path = ctx.dir.join(&fname.text);
            let f = o.factor.filter(|f| *f != 0.0).unwrap_or(1.0);
            let vals = if o.binary {
                read_binary(&path, int)
            } else {
                read_text(&path, int)
            };
            // A bare OS error names neither the data file nor the input file pointing to it.
            let vals = vals.map_err(|e| match e {
                Error::Io(e) => cur.fail(l.no, format!("cannot read {}: {e}", path.display())),
                other => other,
            })?;
            Ok(Array::External(Box::new(ExtArray {
                file: ExtFile {
                    fname: fname.text.clone(),
                    source: Some(path),
                },
                factor: o.factor,
                binary: o.binary,
                iprn: o.iprn,
                data: build(vals, int, f),
            })))
        }
        _ => Err(cur.fail(
            l.no,
            format!(
                "array {} needs CONSTANT, INTERNAL or OPEN/CLOSE, found '{}'",
                v.name, l.words[0].text
            ),
        )),
    }
}

fn read_text(path: &std::path::Path, int: bool) -> Result<Vec<f64>, Error> {
    let text = std::fs::read_to_string(path)?;
    let name = path.display().to_string();
    let inner = Cursor {
        lines: &[],
        pos: 0,
        file: &name,
    };
    let mut vals = Vec::new();
    for l in text_lines(&text) {
        for w in &l.words {
            expand(w, int, l.no, &inner, &mut vals)?;
        }
    }
    Ok(vals)
}

/// MODFLOW 6 binary array records: a 52-byte header (kstp, kper, pertim, totim, text, m1, m2,
/// m3) then m1 * m2 values, repeated until the file ends.
fn read_binary(path: &std::path::Path, int: bool) -> Result<Vec<f64>, Error> {
    let b = std::fs::read(path)?;
    let bad = || Error::Parse {
        file: path.display().to_string(),
        line: 0,
        msg: "binary array file is truncated".into(),
    };
    let i4 = |o: usize| {
        b.get(o..o + 4)
            .map(|s| i32::from_le_bytes(s.try_into().unwrap()))
    };
    let size = if int { 4 } else { 8 };
    let (mut pos, mut out) = (0, Vec::new());
    while pos < b.len() {
        let (m1, m2) = (i4(pos + 40).ok_or_else(bad)?, i4(pos + 44).ok_or_else(bad)?);
        pos += 52;
        // A corrupt header can claim more values than i32 or usize holds.
        let n = (m1.max(0) as usize).checked_mul(m2.max(0) as usize);
        let end = n.and_then(|n| n.checked_mul(size)?.checked_add(pos));
        let data = end.and_then(|e| b.get(pos..e)).ok_or_else(bad)?;
        pos += data.len();
        for c in data.chunks(size) {
            out.push(if int {
                i32::from_le_bytes(c.try_into().unwrap()) as f64
            } else {
                f64::from_le_bytes(c.try_into().unwrap())
            });
        }
    }
    Ok(out)
}
