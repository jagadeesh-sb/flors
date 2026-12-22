//! Turn the words of a record or list row into typed tokens, member by member, using the
//! definition file: cell ids become [`Tok::Cell`], numbers become numbers, the rest stays text.
use super::lex::Word;
use super::Ctx;
use crate::dfn::{Spec, VarSpec};
use crate::value::Tok;

/// A real number as Fortran list-directed input reads it, D exponents included. Words with
/// no digit (`inf`, `nan`, time-series names) are not numbers.
pub(crate) fn parse_f64(s: &str) -> Option<f64> {
    if !s.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    s.replace(['d', 'D'], "e").parse().ok()
}

/// A whole number as Fortran reads it.
pub(crate) fn parse_i64(s: &str) -> Option<i64> {
    s.parse().ok()
}

/// What the rest of a package needs to type its rows.
pub(crate) struct RowCtx<'a> {
    pub(crate) spec: &'static Spec,
    pub(crate) block: &'a str,
    pub(crate) ctx: &'a Ctx<'a>,
    /// Number of auxiliary variables (AUXILIARY option).
    pub(crate) naux: usize,
    /// Optional members the file leaves out, e.g. model names in a mover without MODELNAMES.
    pub(crate) skip: &'a [&'a str],
}

impl RowCtx<'_> {
    fn member(&self, name: &str) -> Option<&'static VarSpec> {
        self.spec.member(self.block, name)
    }

    /// Cell-id width for a member: cellidm2 of an exchange belongs to the second model.
    fn ncell(&self, member: &str) -> Option<usize> {
        if member == "cellidm2" {
            self.ctx.ncell_b
        } else {
            self.ctx.ncell
        }
    }
}

/// A word in a numeric slot: a number when it parses, a word when a name may stand there
/// (time series, NONE, a boundname), an error otherwise.
fn number(w: &Word, int: bool, lenient: bool) -> Result<Tok, String> {
    let t = if int {
        parse_i64(&w.text).map(Tok::Int)
    } else {
        parse_f64(&w.text).map(Tok::Num)
    };
    match t {
        Some(t) => Ok(t),
        None if lenient => Ok(Tok::Str(w.text.clone())),
        None => Err(format!(
            "'{}' is not {}",
            w.text,
            if int { "an integer" } else { "a number" }
        )),
    }
}

fn scalar(v: &VarSpec, w: &Word) -> Result<Tok, String> {
    match v.kind.as_str() {
        "integer" => number(w, true, v.time_series),
        "double" => number(w, false, true),
        _ => Ok(Tok::Str(w.text.clone())),
    }
}

/// Type `words` against `members`; words left over after the last member stay text.
pub(crate) fn type_words(
    rc: &RowCtx,
    members: &[String],
    words: &[Word],
) -> Result<Vec<Tok>, String> {
    let (mut out, p) = type_words_inner(rc, members, words)?;
    out.extend(words[p..].iter().map(|w| Tok::Str(w.text.clone())));
    Ok(out)
}

/// Type the words one member takes from the front of `w`; returns how many it took.
fn type_member(
    rc: &RowCtx,
    m: &'static VarSpec,
    w: &[Word],
    out: &mut Vec<Tok>,
) -> Result<usize, String> {
    let shape = m.shape.trim();
    match m.kind.as_str() {
        "keyword" if m.is_called(&w[0].text) => {
            out.push(Tok::Str(w[0].text.clone()));
            Ok(1)
        }
        "keyword" if m.optional => Ok(0),
        "keyword" => {
            out.push(Tok::Str(w[0].text.clone()));
            Ok(1)
        }
        "record" => {
            let t = type_words_inner(rc, &m.members, w)?;
            out.extend(t.0);
            Ok(t.1)
        }
        "keystring" => keystring(rc, m, w, out),
        "integer" if shape == "(ncelldim)" => Ok(cellid(rc.ncell(&m.name), w, out)),
        _ if m.tagged && m.in_record && m.is_called(&w[0].text) => {
            // A tagged member in a record, e.g. `COLUMNS 10` in a print format.
            out.push(Tok::Str(w[0].text.clone()));
            if w.len() > 1 {
                out.push(scalar(m, &w[1])?);
                return Ok(2);
            }
            Ok(1)
        }
        _ if shape == "(naux)" => {
            let n = rc.naux.min(w.len());
            for x in &w[..n] {
                out.push(number(x, false, true)?);
            }
            Ok(n)
        }
        _ if shape.is_empty() => {
            out.push(scalar(m, &w[0])?);
            Ok(1)
        }
        // Any other shape (any1d, nstp, time_series_names, ...) takes the rest of the line.
        _ => {
            for x in w {
                out.push(match m.kind.as_str() {
                    "integer" => number(x, true, true)?,
                    "double" => number(x, false, true)?,
                    _ => Tok::Str(x.text.clone()),
                });
            }
            Ok(w.len())
        }
    }
}

/// Like [`type_words`] but also reports how many words the members took.
fn type_words_inner(
    rc: &RowCtx,
    members: &[String],
    words: &[Word],
) -> Result<(Vec<Tok>, usize), String> {
    let mut out = Vec::new();
    let mut p = 0;
    for name in members {
        if p >= words.len() {
            break;
        }
        if rc.skip.contains(&name.as_str()) {
            continue;
        }
        if let Some(m) = rc.member(name) {
            p += type_member(rc, m, &words[p..], &mut out)?;
        }
    }
    Ok((out, p))
}

/// A cell id of `n` integers, one-based in the file. A word (e.g. NONE) or a zero keeps the
/// words as they are, since MODFLOW 6 gives those their own meaning.
fn cellid(n: Option<usize>, w: &[Word], out: &mut Vec<Tok>) -> usize {
    let Some(n) = n.filter(|n| *n <= w.len()) else {
        out.push(word_tok(&w[0]));
        return 1;
    };
    // `0 0 0` is an SFR reach with no cell: one token for all n words keeps the columns after
    // it in place. A single `0` already takes one word.
    if n > 1 && w[..n].iter().all(|x| parse_i64(&x.text) == Some(0)) {
        out.push(Tok::Str(vec!["0"; n].join(" ")));
        return n;
    }
    let ids: Option<Vec<usize>> = w[..n]
        .iter()
        .map(|x| {
            parse_i64(&x.text)
                .filter(|i| *i >= 1)
                .map(|i| i as usize - 1)
        })
        .collect();
    match ids {
        Some(ids) => {
            out.push(Tok::Cell(ids));
            n
        }
        None => {
            out.push(word_tok(&w[0]));
            1
        }
    }
}

/// An integer when the word is written as plain digits, otherwise the word itself.
fn word_tok(w: &Word) -> Tok {
    match parse_i64(&w.text) {
        Some(i) if i.to_string() == w.text => Tok::Int(i),
        _ => Tok::Str(w.text.clone()),
    }
}

/// A keystring: the first word names one of its settings, which types the words after it.
fn keystring(
    rc: &RowCtx,
    m: &'static VarSpec,
    w: &[Word],
    out: &mut Vec<Tok>,
) -> Result<usize, String> {
    let setting = m.members.iter().filter_map(|n| rc.member(n)).find(|s| {
        s.is_called(&w[0].text)
            || (s.kind == "record"
                && s.members
                    .first()
                    .and_then(|f| rc.member(f))
                    .is_some_and(|f| f.is_called(&w[0].text)))
    });
    let Some(s) = setting else {
        return Err(format!("'{}' is not a setting of {}", w[0].text, m.name));
    };
    if s.kind == "record" {
        let (t, n) = type_words_inner(rc, &s.members, w)?;
        out.extend(t);
        return Ok(n);
    }
    out.push(Tok::Str(w[0].text.clone()));
    if s.kind == "keyword" || w.len() == 1 {
        return Ok(1);
    }
    let rest = if s.shape.trim().is_empty() {
        1
    } else {
        w.len() - 1
    };
    for x in &w[1..1 + rest] {
        out.push(scalar(s, x)?);
    }
    Ok(1 + rest)
}
