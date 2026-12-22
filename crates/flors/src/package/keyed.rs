//! Blocks named by words or times instead of a period number: OBS `continuous` blocks
//! (`BEGIN continuous FILEOUT heads.csv`) and TAS `time` blocks (`BEGIN time 0.5`).
use super::{Error, Package};
use crate::value::{Tok, Value};

/// A block header as a time, whichever way it was stored (loaded `0` is an integer).
fn header_time(h: &[Tok]) -> Option<f64> {
    match h {
        [Tok::Num(t)] => Some(*t),
        [Tok::Int(i)] => Some(*i as f64),
        [Tok::Str(s)] => s.parse().ok(),
        _ => None,
    }
}

impl Package {
    /// Set `name` in the block whose BEGIN line carries `header` after the block name,
    /// starting that block when there is none.
    pub fn set_at(
        &mut self,
        header: Vec<Tok>,
        name: &str,
        val: impl Into<Value>,
    ) -> Result<&mut Self, Error> {
        let val = val.into();
        let v = self.check(name, &val)?;
        let block = v.block.clone();
        self.put(&block, header, &v.name.clone(), val);
        Ok(self)
    }

    /// `name` in the block whose BEGIN line carries `header`.
    pub fn get_at(&self, header: &[Tok], name: &str) -> Option<&Value> {
        let n = name.to_ascii_lowercase();
        let b = self
            .blocks
            .iter()
            .find(|b| b.header == header && b.vars.iter().any(|(k, _)| *k == n))?;
        b.vars.iter().find(|(k, _)| *k == n).map(|(_, v)| v)
    }

    /// Add an OBS `continuous` block writing `fileout` (FloPy's `continuous={file: rows}`),
    /// in binary when `binary`. Rows are `[name, type, id]` or `[name, type, id, id2]`; a
    /// [`Tok::Cell`] id is zero-based and written one-based.
    pub fn add_continuous(
        &mut self,
        fileout: &str,
        binary: bool,
        rows: Vec<Vec<Tok>>,
    ) -> Result<&mut Self, Error> {
        let mut header = vec![Tok::Str("FILEOUT".into()), Tok::Str(fileout.into())];
        if binary {
            header.push(Tok::Str("BINARY".into()));
        }
        self.set_at(header, "continuous", Value::Rows(rows))
    }

    /// Output files of the OBS `continuous` blocks, in block order.
    pub fn continuous_files(&self) -> Vec<String> {
        let file = |h: &[Tok]| match h {
            [Tok::Str(k), Tok::Str(f), ..] if k.eq_ignore_ascii_case("fileout") => Some(f.clone()),
            _ => None,
        };
        self.blocks
            .iter()
            .filter(|b| b.name == "continuous")
            .filter_map(|b| file(&b.header))
            .collect()
    }

    /// Set `name` in the TAS `time` block at `time` (any real time, e.g. 0.5), keeping the
    /// blocks in time order as MODFLOW 6 requires; an existing block at that time is reused.
    pub fn set_at_time(
        &mut self,
        time: f64,
        name: &str,
        val: impl Into<Value>,
    ) -> Result<&mut Self, Error> {
        let val = val.into();
        let v = self.check(name, &val)?;
        let (block, var) = (v.block.clone(), v.name.clone());
        let at = self
            .blocks
            .iter()
            .position(|b| b.name == block && header_time(&b.header) == Some(time));
        let header = match at {
            Some(i) => self.blocks[i].header.clone(),
            None => vec![Tok::Num(time)],
        };
        self.put(&block, header, &var, val);
        // The writer keeps blocks without a period number in stored order, so the order
        // stored here is the order written. Loaded whole-number times are made reals so
        // the writer does not sort them as period numbers ahead of the rest.
        let mut timed: Vec<_> = Vec::new();
        let mut i = 0;
        while i < self.blocks.len() {
            if self.blocks[i].name == block {
                timed.push(self.blocks.remove(i));
            } else {
                i += 1;
            }
        }
        for b in &mut timed {
            if let Some(t) = header_time(&b.header) {
                b.header = vec![Tok::Num(t)];
            }
        }
        timed.sort_by(|a, b| {
            header_time(&a.header)
                .partial_cmp(&header_time(&b.header))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        self.blocks.extend(timed);
        Ok(self)
    }

    /// Times of the blocks called `block` (TAS `time`), in stored order.
    pub fn times(&self, block: &str) -> Vec<f64> {
        self.blocks
            .iter()
            .filter(|b| b.name == block)
            .filter_map(|b| header_time(&b.header))
            .collect()
    }
}
