//! zbud6's CSV output read into FloPy's zone budget table (`_read_zb_csv2` with
//! `add_prefix=False`, then `_zb_dict_to_recarray`).
use std::io;
use std::path::Path;

/// One row of the table: one budget term at one time, a value per zone.
#[derive(Debug, Clone, PartialEq)]
pub struct ZbRecord {
    /// Total time (NaN when the file has no TOTIM column).
    pub totim: f64,
    /// Time step, zero-based.
    pub time_step: i64,
    /// Stress period, zero-based.
    pub stress_period: i64,
    /// Term name: `STO_SS_IN`, `FROM_ZONE_0`, `TO_ZONE_2`, ...
    pub name: String,
    /// One value per zone, in the order of [`ZoneBudgetTable::zone_names`].
    pub values: Vec<f64>,
}

/// FloPy's zone budget record array: fields `totim`, `time_step`, `stress_period`, `name`
/// and one per zone.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneBudgetTable {
    /// True when the file has a TOTIM column (zbud6 always writes one).
    pub has_totim: bool,
    /// Zone field names: `ZONE_n`, or the alias of zone n.
    pub zone_names: Vec<String>,
    /// Rows in file order: for each time, every term in column order.
    pub records: Vec<ZbRecord>,
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

/// A header word as FloPy names its column.
fn column_name(raw: &str) -> String {
    let col = raw.replace('-', "_");
    match col.as_str() {
        "STEP" => "KSTP".into(),
        "PERIOD" => "KPER".into(),
        "IN_OUT" => "IN-OUT".into(),
        _ => col.split_whitespace().collect::<Vec<_>>().join("_"),
    }
}

/// numpy's `genfromtxt` gives NaN for an empty or unreadable field.
fn number(f: &str) -> f64 {
    f.trim().parse().unwrap_or(f64::NAN)
}

/// Columns of a zbud6 CSV text, by FloPy's names, in first-seen order. A name seen twice
/// keeps its first place and its last values, as a Python dict does.
fn columns(text: &str) -> io::Result<Vec<(String, Vec<f64>)>> {
    let mut lines = text.lines();
    let head = lines.next().ok_or_else(|| bad("empty zone budget CSV"))?;
    let names: Vec<String> = head
        .to_uppercase()
        .trim()
        .split(',')
        .filter(|c| !c.is_empty())
        .map(|c| column_name(c.trim()))
        .collect();
    let mut rows: Vec<Vec<f64>> = Vec::new();
    for line in lines {
        let line = line.split('#').next().unwrap_or("");
        if line.trim().is_empty() {
            continue;
        }
        let row: Vec<f64> = line.split(',').map(number).collect();
        if rows.first().is_some_and(|r| r.len() != row.len()) {
            return Err(bad(format!("a CSV row has {} fields", row.len())));
        }
        rows.push(row);
    }
    let width = rows.first().map_or(names.len(), Vec::len);
    // FloPy drops the last column when the rows are one wider than the header (a trailing
    // comma); any other mismatch is an error.
    if width != names.len() && width != names.len() + 1 {
        return Err(bad(format!(
            "{} header names for {width} fields per row",
            names.len()
        )));
    }
    let mut out: Vec<(String, Vec<f64>)> = Vec::new();
    for (i, n) in names.into_iter().enumerate() {
        let col: Vec<f64> = rows.iter().map(|r| r[i]).collect();
        match out.iter_mut().find(|(k, _)| *k == n) {
            Some(slot) => slot.1 = col,
            None => out.push((n, col)),
        }
    }
    Ok(out)
}

/// Python's `int()` of a float field (truncation toward zero).
fn int(v: f64) -> i64 {
    v.trunc() as i64
}

impl ZoneBudgetTable {
    /// Read a zbud6 CSV file. `aliases` name zones as `ZoneFile6.aliases` do.
    pub fn read_csv(path: impl AsRef<Path>, aliases: &[(i64, String)]) -> io::Result<Self> {
        let text = std::fs::read_to_string(path.as_ref())
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.as_ref().display())))?;
        Self::from_csv_text(&text, aliases)
    }

    /// Parse the text of a zbud6 CSV file.
    pub fn from_csv_text(text: &str, aliases: &[(i64, String)]) -> io::Result<Self> {
        let cols = columns(text)?;
        let col = |name: &str| cols.iter().find(|(k, _)| k == name).map(|(_, v)| v);
        let need = |name: &str| col(name).ok_or_else(|| bad(format!("no {name} column")));
        let zone = need("ZONE")?;
        let (kstp, kper) = (need("KSTP")?, need("KPER")?);
        let totim = col("TOTIM");
        let mut zones = zone.clone();
        zones.sort_by(f64::total_cmp);
        zones.dedup();
        let zone_names = zones
            .iter()
            .map(|&z| {
                let alias = aliases.iter().find(|(a, _)| *a as f64 == z);
                alias.map_or(format!("ZONE_{}", int(z)), |(_, n)| n.clone())
            })
            .collect();
        let mut records = Vec::new();
        let nz = zones.len().max(1);
        for start in (0..zone.len()).step_by(nz) {
            let end = start + nz;
            if end > zone.len() {
                return Err(bad("the last time has fewer rows than there are zones"));
            }
            let here = &zone[start..end];
            // FloPy's reorder when a time lists its zones in another order, kept as written.
            let order: Vec<usize> = match here == zones.as_slice() {
                true => (0..nz).collect(),
                false => here
                    .iter()
                    .map(|z| zones.iter().position(|x| x == z).unwrap_or(0))
                    .collect(),
            };
            for (name, values) in &cols {
                if matches!(name.as_str(), "KSTP" | "KPER" | "TOTIM" | "ZONE") {
                    continue;
                }
                let tmp = &values[start..end];
                records.push(ZbRecord {
                    totim: totim.map_or(f64::NAN, |t| t[start]),
                    time_step: int(kstp[start] - 1.0),
                    stress_period: int(kper[start] - 1.0),
                    name: name.clone(),
                    values: order.iter().map(|&i| tmp[i]).collect(),
                });
            }
        }
        Ok(ZoneBudgetTable {
            has_totim: totim.is_some(),
            zone_names,
            records,
        })
    }

    /// The values of one zone field, one per record.
    pub fn zone(&self, name: &str) -> Option<Vec<f64>> {
        let i = self.zone_names.iter().position(|z| z == name)?;
        Some(self.records.iter().map(|r| r.values[i]).collect())
    }

    /// Record names, sorted and unique (FloPy's `get_record_names`).
    pub fn record_names(&self) -> Vec<String> {
        let mut n: Vec<String> = self.records.iter().map(|r| r.name.clone()).collect();
        n.sort();
        n.dedup();
        n
    }
}
