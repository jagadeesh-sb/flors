//! FloPy-style getters and setters: typed scalars, array layers, per-period list
//! dictionaries and records whose keywords are filled in from the definition.
use super::{Error, Package};
use crate::dfn::{Spec, VarSpec};
use crate::value::{Array, Tok, Value};
use std::collections::BTreeMap;

/// Rows of a list keyed by zero-based stress period, as FloPy's `stress_period_data`.
pub type PeriodRows = BTreeMap<usize, Vec<Vec<Tok>>>;

fn is_word(t: Option<&Tok>, name: &str) -> bool {
    matches!(t, Some(Tok::Str(s)) if s.eq_ignore_ascii_case(name))
}

/// Put the keywords FloPy adds around the values a user gives a record: `["m.hds"]` for
/// `head_filerecord` becomes `HEAD FILEOUT m.hds`, `("HEAD", "ALL")` for `saverecord`
/// becomes `SAVE HEAD ALL`. Values that already hold a keyword are kept as given.
fn fill(spec: &Spec, block: &str, members: &[String], vals: &[Tok], at: &mut usize) -> Vec<Tok> {
    let mut out = Vec::new();
    for name in members {
        let Some(m) = spec.member(block, name) else {
            continue;
        };
        let here = vals.get(*at);
        match m.kind.as_str() {
            "keyword" if is_word(here, name) => {
                out.push(here.unwrap().clone());
                *at += 1;
            }
            "keyword" if !m.optional => out.push(Tok::Str(name.to_ascii_uppercase())),
            "keyword" => {}
            "record" => out.extend(fill(spec, block, &m.members, vals, at)),
            "keystring" => {
                out.extend(vals[(*at).min(vals.len())..].iter().cloned());
                *at = vals.len();
            }
            _ if m.tagged && is_word(here, name) => {
                out.extend(vals[*at..(*at + 2).min(vals.len())].iter().cloned());
                *at += 2;
            }
            _ if here.is_some() => {
                if m.tagged {
                    out.push(Tok::Str(name.to_ascii_uppercase()));
                }
                out.push(here.unwrap().clone());
                *at += 1;
            }
            _ => {}
        }
    }
    out
}

fn record_spec<'a>(p: &'a Package, name: &str) -> Result<&'a VarSpec, Error> {
    let v = p.spec.var(name).filter(|v| v.kind == "record");
    v.ok_or_else(|| Error::WrongKind {
        component: p.spec.component.clone(),
        name: name.into(),
        kind: p
            .spec
            .var(name)
            .map_or("unknown".into(), |v| v.kind.clone()),
    })
}

impl Package {
    /// A whole-number variable, e.g. `nlay` (FloPy's `pkg.nlay.get_data()`).
    pub fn get_int(&self, name: &str) -> Option<i64> {
        match self.get(name)? {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }

    /// A real variable; whole numbers count too.
    pub fn get_f64(&self, name: &str) -> Option<f64> {
        match self.get(name)? {
            Value::Num(x) => Some(*x),
            Value::Int(i) => Some(*i as f64),
            _ => None,
        }
    }

    /// A word variable, e.g. `length_units`.
    pub fn get_str(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    /// True when keyword option `name` is on.
    pub fn get_flag(&self, name: &str) -> bool {
        matches!(self.get(name), Some(Value::Flag(true)))
    }

    /// True when any block holds data for `name` (FloPy's `has_data`).
    pub fn has_data(&self, name: &str) -> bool {
        let n = name.to_ascii_lowercase();
        self.blocks
            .iter()
            .any(|b| b.vars.iter().any(|(k, _)| *k == n))
    }

    /// Take `name` out of the non-indexed blocks, so it is not written (FloPy's
    /// `set_data(None)`); returns the old value.
    pub fn unset(&mut self, name: &str) -> Option<Value> {
        let n = name.to_ascii_lowercase();
        let b = self.blocks.iter_mut().filter(|b| b.header.is_empty());
        for blk in b {
            if let Some(i) = blk.vars.iter().position(|(k, _)| *k == n) {
                return Some(blk.vars.remove(i).1);
            }
        }
        None
    }

    /// Take `name` out of indexed block `index` (one-based period), dropping the block when
    /// nothing is left, so MODFLOW 6 reuses the previous period's data there (FloPy's
    /// `remove_transient_key`); returns the old value.
    pub fn unset_in(&mut self, index: usize, name: &str) -> Option<Value> {
        let n = name.to_ascii_lowercase();
        let b = self
            .blocks
            .iter()
            .position(|b| b.index() == Some(index) && b.vars.iter().any(|(k, _)| *k == n))?;
        let vars = &mut self.blocks[b].vars;
        let i = vars.iter().position(|(k, _)| *k == n)?;
        let old = vars.remove(i).1;
        if vars.is_empty() {
            self.blocks.remove(b);
        }
        Some(old)
    }

    /// Layer `layer` (zero-based) of a grid array with `ncpl` cells per layer (FloPy's
    /// `get_data(layer=...)`); constants are repeated, FACTOR applied.
    pub fn get_array_layer(&self, name: &str, layer: usize, ncpl: usize) -> Option<Vec<f64>> {
        let Value::Array(a) = self.get(name)? else {
            return None;
        };
        match a {
            Array::Layered(ls) => Some(ls.get(layer)?.values(ncpl)),
            Array::Const(_) | Array::ConstInt(_) => Some(a.values(ncpl)),
            _ => {
                let v = a.values(ncpl * (layer + 1));
                v.get(layer * ncpl..(layer + 1) * ncpl).map(<[f64]>::to_vec)
            }
        }
    }

    /// Replace layer `layer` of an `nlay`-layer array, making it LAYERED first when it is
    /// not (FloPy's `make_layered` then `set_data(data, layer=...)`).
    pub fn set_array_layer(
        &mut self,
        name: &str,
        layer: usize,
        nlay: usize,
        ncpl: usize,
        arr: Array,
    ) -> Result<&mut Self, Error> {
        // Integer arrays stay integer: MODFLOW 6 and the loader refuse `1.0` in IDOMAIN.
        let int = self.spec.var(name).is_some_and(|v| v.kind == "integer");
        let mut layers = match self.get(name) {
            Some(Value::Array(Array::Layered(ls))) if ls.len() == nlay => ls.clone(),
            Some(Value::Array(a)) => {
                let all = a.values(nlay * ncpl);
                let one = |k: usize| {
                    let part = &all[k * ncpl..(k + 1) * ncpl];
                    match a {
                        Array::Const(c) => Array::Const(*c),
                        Array::ConstInt(c) => Array::ConstInt(*c),
                        _ if int => Array::Ints(part.iter().map(|v| *v as i64).collect()),
                        _ => Array::Values(part.to_vec()),
                    }
                };
                (0..nlay).map(one).collect()
            }
            _ if int => vec![Array::ConstInt(0); nlay],
            _ => vec![Array::Const(0.0); nlay],
        };
        let slot = layers.get_mut(layer).ok_or_else(|| Error::WrongKind {
            component: self.spec.component.clone(),
            name: format!("{name} layer {layer}"),
            kind: format!("array of {nlay} layers"),
        })?;
        *slot = arr;
        self.set(name, Array::Layered(layers))
    }

    /// Every period's rows of list `name`, keyed by zero-based period as FloPy's
    /// `get_data()`. Periods without a block are absent: MODFLOW 6 reuses the last list.
    /// Periods whose list sits in a binary OPEN/CLOSE file are absent too, since reading
    /// binary lists is not built yet; [`Package::external_in`] names their files.
    pub fn get_period_dict(&self, name: &str) -> PeriodRows {
        let n = name.to_ascii_lowercase();
        let mut out = BTreeMap::new();
        for b in &self.blocks {
            let (Some(k), Some((_, v))) = (b.index(), b.vars.iter().find(|(x, _)| *x == n)) else {
                continue;
            };
            if let (Some(k), Some(rows)) = (k.checked_sub(1), super::rows_of(v)) {
                out.insert(k, rows);
            }
        }
        out
    }

    /// Set the rows of list `name` for each zero-based period in `data` (FloPy's
    /// `set_data(dict)`); periods not in `data` keep what they had.
    pub fn set_period_dict(&mut self, name: &str, data: PeriodRows) -> Result<&mut Self, Error> {
        for (k, rows) in data {
            self.set_in(k + 1, name, Value::Rows(rows))?;
        }
        Ok(self)
    }

    /// Add rows to list `name` of one-based period `kper` (FloPy's `append_data`).
    pub fn append_rows_in(
        &mut self,
        kper: usize,
        name: &str,
        rows: Vec<Vec<Tok>>,
    ) -> Result<&mut Self, Error> {
        let mut all = self.get_rows_in(kper, name).unwrap_or_default();
        all.extend(rows);
        self.set_in(kper, name, Value::Rows(all))
    }

    /// The rows MODFLOW 6 uses in one-based period `kper`: those of the last period block
    /// at or before it. `None` when that block keeps its list in a binary OPEN/CLOSE file:
    /// reading binary lists is not built yet, and the earlier rows would be wrong.
    pub fn active_rows(&self, name: &str, kper: usize) -> Option<Vec<Vec<Tok>>> {
        let n = name.to_ascii_lowercase();
        let last = self
            .blocks
            .iter()
            .filter(|b| b.index().is_some_and(|i| (1..=kper).contains(&i)))
            .filter(|b| b.external.is_some() || b.vars.iter().any(|(k, _)| *k == n))
            .max_by_key(|b| b.index())?;
        super::rows_of(&last.vars.iter().find(|(k, _)| *k == n)?.1)
    }

    /// The tokens of record `name`, e.g. `HEAD FILEOUT m.hds`.
    pub fn get_record(&self, name: &str) -> Option<Vec<Tok>> {
        match self.get(name)? {
            Value::Record(r) => Some(r.clone()),
            _ => None,
        }
    }

    /// Set record `name` from its values, the definition's keywords added as FloPy adds
    /// them: `set_record("head_filerecord", vec!["m.hds".into()])`.
    pub fn set_record(&mut self, name: &str, values: Vec<Tok>) -> Result<&mut Self, Error> {
        let r = self.filled(name, &values)?;
        self.set(name, Value::Record(r))
    }

    /// Several records of `name` in one-based period block `kper`, keywords filled in as
    /// [`Package::set_record`] does: `("HEAD", "ALL")` for `saverecord` is `SAVE HEAD ALL`.
    pub fn set_records_in(
        &mut self,
        kper: usize,
        name: &str,
        rows: Vec<Vec<Tok>>,
    ) -> Result<&mut Self, Error> {
        let filled = rows
            .iter()
            .map(|r| self.filled(name, r))
            .collect::<Result<Vec<_>, _>>()?;
        let val = match <[_; 1]>::try_from(filled) {
            Ok([one]) => Value::Record(one),
            Err(many) => Value::Rows(many),
        };
        self.set_in(kper, name, val)
    }

    fn filled(&self, name: &str, values: &[Tok]) -> Result<Vec<Tok>, Error> {
        let v = record_spec(self, name)?;
        let mut at = 0;
        let mut r = fill(self.spec, &v.block, &v.members, values, &mut at);
        r.extend(values.get(at..).unwrap_or_default().iter().cloned());
        Ok(r)
    }
}
