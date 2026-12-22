//! Picking budget records by index, time, term and package, as FloPy's
//! `CellBudgetFile.get_data`, `get_indices` and `get_ts` do.
use super::budget::{BudgetData, CellBudgetFile};
use super::bytes::missing;
use std::io;

/// Which records to return; unset fields do not filter. Names match FloPy's way: the
/// upper-cased name is looked for inside each stored 16-character name, and the first stored
/// name that contains it is used (so `"wel"` selects `WEL`, and `"STO"` selects `STO-SS`).
#[derive(Debug, Clone, Default)]
pub struct Selection {
    /// Zero-based record number.
    pub idx: Option<usize>,
    /// Zero-based (kstp, kper).
    pub kstpkper: Option<(i32, i32)>,
    /// Simulation time, matched with numpy's `isclose` tolerances (rtol 1e-5, atol 1e-8).
    pub totim: Option<f64>,
    /// Budget term, e.g. `FLOW-JA-FACE`.
    pub text: Option<String>,
    /// Package the flow belongs to.
    pub paknam: Option<String>,
    /// Package on the other side, e.g. a named `WEL` package.
    pub paknam2: Option<String>,
}

impl Selection {
    /// Select by budget term.
    pub fn text(text: &str) -> Self {
        Selection {
            text: Some(text.into()),
            ..Default::default()
        }
    }

    /// Also require a zero-based (kstp, kper).
    pub fn at_kstpkper(mut self, kstp: i32, kper: i32) -> Self {
        self.kstpkper = Some((kstp, kper));
        self
    }

    /// Also require a simulation time.
    pub fn at_totim(mut self, totim: f64) -> Self {
        self.totim = Some(totim);
        self
    }
}

impl CellBudgetFile {
    fn find(list: &[String], name: &str, what: &str) -> io::Result<String> {
        let up = name.to_uppercase();
        list.iter()
            .find(|t| t.contains(&up))
            .cloned()
            .ok_or_else(|| {
                missing(format!(
                    "The specified {what} string is not in the budget file: {name}"
                ))
            })
    }

    /// Zero-based record numbers matching every set field of `sel`, in file order. An
    /// empty selection is an error, as in FloPy.
    pub fn get_indices(&self, sel: &Selection) -> io::Result<Vec<usize>> {
        let text = match &sel.text {
            Some(t) => Some(Self::find(&self.textlist, t, "text")?),
            None => None,
        };
        let pak = match &sel.paknam {
            Some(t) => Some(Self::find(&self.paknam, t, "package name")?),
            None => None,
        };
        let pak2 = match &sel.paknam2 {
            Some(t) => Some(Self::find(&self.paknam2, t, "package name")?),
            None => None,
        };
        if sel.idx.is_none()
            && sel.kstpkper.is_none()
            && sel.totim.is_none()
            && text.is_none()
            && pak.is_none()
            && pak2.is_none()
        {
            return Err(missing("give an index, kstpkper, totim or text"));
        }
        let keep = |i: usize| {
            let (h, raw) = (&self.headers[i], &self.raw[i]);
            sel.idx.is_none_or(|x| x == i)
                && sel
                    .kstpkper
                    .is_none_or(|(s, p)| h.kstp == s + 1 && h.kper == p + 1)
                && sel
                    .totim
                    .is_none_or(|t| (h.totim - t).abs() <= 1e-8 + 1e-5 * t.abs())
                && text.as_ref().is_none_or(|t| &raw[0] == t)
                && pak.as_ref().is_none_or(|t| &raw[1] == t)
                && pak2.as_ref().is_none_or(|t| &raw[2] == t)
        };
        Ok((0..self.len()).filter(|&i| keep(i)).collect())
    }

    /// Decoded records matching `sel`, in file order.
    pub fn get_data(&self, sel: &Selection) -> io::Result<Vec<BudgetData>> {
        self.get_indices(sel)?
            .into_iter()
            .map(|i| self.get_record(i))
            .collect()
    }

    /// Record `idx` spread over the grid (FloPy's `full3D=True`), `None` where no entry
    /// falls. For `q` the entries of one cell are summed starting from 0.0; for an auxiliary
    /// column the last entry wins. Array records come back whole, every value present.
    pub fn full3d(&self, idx: usize, variable: &str) -> io::Result<Vec<Option<f64>>> {
        let d = match self.get_record(idx)? {
            BudgetData::Array(v) => return Ok(v.into_iter().map(Some).collect()),
            BudgetData::List(d) => d,
        };
        let col = d
            .column(variable)
            .ok_or_else(|| missing(format!("variable '{variable}' not found in record")))?;
        let n = self.shape.0 * self.shape.1 * self.shape.2;
        let (mut val, mut set) = (vec![0.0; n], vec![false; n]);
        for (&node, &v) in d.node.iter().zip(col) {
            let i = usize::try_from(node - 1)
                .ok()
                .filter(|&i| i < n)
                .ok_or_else(|| missing(format!("node {node} outside a grid of {n} cells")))?;
            if variable == "q" {
                val[i] += v;
            } else {
                val[i] = v;
            }
            set[i] = true;
        }
        Ok(val
            .into_iter()
            .zip(set)
            .map(|(v, s)| s.then_some(v))
            .collect())
    }

    /// Time series of flow `q` for one budget term at zero-based (layer, row, col) cells, as
    /// FloPy computes it without a model grid: one row per (kstp, kper) holding the time then
    /// one value per cell; NaN where the cell has no entry or the step has no such record.
    /// Only the first matching record of a step is used.
    pub fn get_ts(&self, text: &str, cells: &[(usize, usize, usize)]) -> io::Result<Vec<Vec<f64>>> {
        let (nl, nr, nc) = self.shape;
        for &(k, i, j) in cells {
            if k >= nl || i >= nr || j >= nc {
                return Err(missing(format!("cell ({k}, {i}, {j}) out of range")));
            }
        }
        let steps = self.kstpkper();
        let mut out = Vec::with_capacity(steps.len());
        for (n, &(s, p)) in steps.iter().enumerate() {
            let mut row = vec![f64::NAN; cells.len() + 1];
            row[0] = self.times.get(n).copied().unwrap_or(f64::NAN);
            let ids = self.get_indices(&Selection::text(text).at_kstpkper(s, p))?;
            if let Some(&first) = ids.first() {
                let (shape, v) = (self.record_shape(first), self.full3d(first, "q")?);
                for (c, &(k, i, j)) in cells.iter().enumerate() {
                    let at = (k * shape.1 + i) * shape.2 + j;
                    row[c + 1] = v.get(at).copied().flatten().unwrap_or(f64::NAN);
                }
            }
            out.push(row);
        }
        Ok(out)
    }

    /// Shape of the array `full3d` returns for record `idx`.
    fn record_shape(&self, idx: usize) -> (usize, usize, usize) {
        let h = &self.headers[idx];
        if h.imeth == 6 {
            return self.shape;
        }
        let d = |v: i32| v.unsigned_abs() as usize;
        (d(h.nlay), d(h.nrow), d(h.ncol))
    }
}
