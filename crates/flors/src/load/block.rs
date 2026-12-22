//! Read one block of a package file into its variables: keywords, tagged values, records,
//! arrays and list rows, matched against the definition file as MODFLOW 6's input loader does.
use super::array::{read_array, Cursor};
use super::lex::{self, Line, RawBlock, Word};
use super::typing::{parse_f64, parse_i64, type_words, RowCtx};
use super::Ctx;
use crate::dfn::{Spec, VarSpec};
use crate::package::{Error, ExtList, Package};
use crate::value::{ExtFile, Tok, Value};

fn fail(file: &str, line: usize, msg: String) -> Error {
    Error::Parse {
        file: file.into(),
        line,
        msg,
    }
}

/// How many of a record's leading keywords the line repeats, in order. A tagged value such
/// as `INNER_RCLOSE 1e-6` counts as its keyword followed by its value.
fn keyword_prefix(spec: &Spec, block: &str, rec: &VarSpec, words: &[Word]) -> usize {
    let (mut n, mut p) = (0, 0);
    for name in &rec.members {
        match (spec.member(block, name), words.get(p)) {
            (Some(m), Some(w)) if m.kind == "keyword" && m.is_called(&w.text) => p += 1,
            (Some(m), Some(w)) if m.tagged && m.is_called(&w.text) => p += 2,
            _ => break,
        }
        n += 1;
    }
    n
}

/// The variable a line sets, by its first word. A record that matches two or more of its
/// keywords wins (`HEAD FILEOUT` over `HEAD PRINT_FORMAT`); then a variable of that name;
/// then a record matching its first keyword only.
fn find_var(spec: &'static Spec, block: &str, words: &[Word]) -> Option<&'static VarSpec> {
    let rec = spec
        .top_level(block)
        .filter(|v| v.kind == "record")
        .map(|v| (v, keyword_prefix(spec, block, v, words)))
        .filter(|(_, n)| *n > 0)
        .max_by_key(|(_, n)| *n);
    let direct = spec
        .top_level(block)
        .find(|v| v.kind != "record" && v.kind != "recarray" && v.is_called(&words[0].text));
    match (rec, direct) {
        (Some((r, n)), _) if n >= 2 => Some(r),
        (_, Some(d)) => Some(d),
        (Some((r, _)), None) => Some(r),
        _ => None,
    }
}

/// A tagged value such as `NLAY 3` or `AUXILIARY a b`. Numbers must parse: MODFLOW 6 stops on
/// a bad number in these lines.
fn scalar_value(v: &VarSpec, l: &Line, file: &str) -> Result<Value, Error> {
    let w = l
        .words
        .get(1)
        .ok_or_else(|| fail(file, l.no, format!("{} needs a value", v.name)))?;
    if !v.shape.trim().is_empty() && v.kind == "string" {
        let ts = l.words[1..].iter().map(|w| Tok::Str(w.text.clone()));
        return Ok(Value::Record(ts.collect()));
    }
    let bad = |what: &str| fail(file, l.no, format!("{} '{}' is not {what}", v.name, w.text));
    match v.kind.as_str() {
        "integer" => parse_i64(&w.text)
            .map(Value::Int)
            .ok_or_else(|| bad("an integer")),
        "double" => match parse_f64(&w.text) {
            Some(x) => Ok(Value::Num(x)),
            None if v.time_series => Ok(Value::Str(w.text.clone())),
            None => Err(bad("a number")),
        },
        _ => Ok(Value::Str(w.text.clone())),
    }
}

fn header_tok(w: &Word) -> Tok {
    match parse_i64(&w.text) {
        Some(i) if i.to_string() == w.text => Tok::Int(i),
        _ => Tok::Str(w.text.clone()),
    }
}

/// The words after the block name. MODFLOW 6 reads a block number as the first word and
/// ignores the rest, so `period 02` and `period 2  # note` are both period 2.
fn header_toks(spec: &Spec, block: &str, words: &[Word]) -> Vec<Tok> {
    match words.first().and_then(|w| parse_i64(&w.text)) {
        Some(i) if spec.is_numbered(block) => vec![Tok::Int(i)],
        _ => words.iter().map(header_tok).collect(),
    }
}

/// Names given by the AUXILIARY option, lower case.
fn aux_names(pkg: &Package) -> Vec<String> {
    let toks = match pkg.get("auxiliary") {
        Some(Value::Record(t)) => t.clone(),
        Some(Value::Rows(r)) => r.concat(),
        Some(Value::Str(s)) => vec![Tok::Str(s.clone())],
        _ => Vec::new(),
    };
    toks.iter()
        .filter_map(|t| t.as_str().map(str::to_ascii_lowercase))
        .collect()
}

/// Members MODFLOW 6 reads only when an option asks for them: the mover's model names come
/// with MODELNAMES alone.
fn absent_members(pkg: &Package) -> &'static [&'static str] {
    if pkg.spec.component == "gwf-mvr" && pkg.get("modelnames").is_none() {
        &["mname", "mname1", "mname2"]
    } else {
        &[]
    }
}

/// A block whose first line is `OPEN/CLOSE file`: MODFLOW 6 reads the block's lines from that
/// file. Returns the lines to read, or `None` for binary list data, which flors copies but
/// does not parse.
fn external_lines(
    pkg: &mut Package,
    blk: usize,
    raw: &RawBlock,
    ctx: &Ctx,
    file: &str,
) -> Result<Option<Vec<Line>>, Error> {
    let l = &raw.lines[0];
    if raw.lines.len() > 1 {
        let msg = "lines after OPEN/CLOSE in the same block: not built yet".into();
        return Err(fail(file, raw.lines[1].no, msg));
    }
    let fname = l
        .words
        .get(1)
        .ok_or_else(|| fail(file, l.no, "OPEN/CLOSE has no file name".into()))?;
    let path = ctx.dir.join(&fname.text);
    let options: Vec<Tok> = l.words[2..]
        .iter()
        .map(|w| Tok::Str(w.text.clone()))
        .collect();
    let binary = l.words[2..].iter().any(|w| w.upper() == "(BINARY)");
    pkg.set_external(
        blk,
        ExtList {
            file: ExtFile {
                fname: fname.text.clone(),
                source: Some(path.clone()),
            },
            options,
        },
    );
    if binary {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| fail(file, l.no, format!("cannot read {}: {e}", path.display())))?;
    Ok(Some(lex::lines(&text)))
}

/// Read one block into `pkg`.
pub(crate) fn load_block(
    pkg: &mut Package,
    raw: &RawBlock,
    ctx: &Ctx,
    file: &str,
) -> Result<(), Error> {
    let spec = pkg.spec;
    let block = raw.name.as_str();
    if !spec.blocks.iter().any(|(b, _)| b == block) {
        return Err(fail(
            file,
            raw.begin,
            format!("{} has no block called {block}", spec.component),
        ));
    }
    let blk = pkg.begin_block(block, header_toks(spec, block, &raw.header));
    let open_close = raw
        .lines
        .first()
        .is_some_and(|l| l.first_upper() == "OPEN/CLOSE");
    // Grid arrays carry OPEN/CLOSE on their own control records, never for the whole block.
    let ext;
    let lines: &[Line] = if open_close && block != "griddata" {
        match external_lines(pkg, blk, raw, ctx, file)? {
            Some(l) => {
                ext = l;
                &ext
            }
            None => return Ok(()),
        }
    } else {
        &raw.lines
    };
    let aux = aux_names(pkg);
    let rc = RowCtx {
        spec,
        block,
        ctx,
        naux: aux.len(),
        skip: absent_members(pkg),
    };
    let recarray = spec.top_level(block).find(|v| v.kind == "recarray");
    let just = spec.top_level(block).find(|v| v.just_data);
    // Array packages (RCHA, EVTA) give each auxiliary array under its own name.
    let aux_array = spec
        .top_level(block)
        .find(|v| v.name == "aux" && v.is_array());
    let mut rows = Vec::new();
    let mut cur = Cursor {
        lines,
        pos: 0,
        file,
    };
    while let Some(l) = lines.get(cur.pos) {
        if let Some(j) = just {
            let val = read_array(j, None, &mut cur, ctx)?;
            pkg.add_loaded(blk, &j.name, val);
            continue;
        }
        cur.pos += 1;
        let typed = |members: &[String]| {
            type_words(&rc, members, &l.words).map_err(|m| fail(file, l.no, m))
        };
        let name = l.words[0].text.to_ascii_lowercase();
        if let Some(a) = aux_array.filter(|_| aux.contains(&name)) {
            let val = read_array(a, Some(l), &mut cur, ctx)?;
            pkg.add_loaded(blk, &name, val);
            continue;
        }
        let val = match find_var(spec, block, &l.words) {
            Some(v) if v.is_array() => (v, read_array(v, Some(l), &mut cur, ctx)?),
            Some(v) if v.kind == "keyword" => (v, Value::Flag(true)),
            Some(v) if v.kind == "record" => (v, Value::Record(typed(&v.members)?)),
            Some(v) => (v, scalar_value(v, l, file)?),
            None => match recarray {
                Some(ra) => {
                    rows.push(typed(&ra.members)?);
                    continue;
                }
                None => {
                    let msg = format!("unknown keyword '{}' in block {block}", l.words[0].text);
                    return Err(fail(file, l.no, msg));
                }
            },
        };
        pkg.add_loaded(blk, &val.0.name, val.1);
    }
    if let Some(ra) = recarray {
        pkg.add_loaded(blk, &ra.name, Value::Rows(rows));
    }
    Ok(())
}
