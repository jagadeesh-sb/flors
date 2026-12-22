//! Budget tables in a MODFLOW 6 listing file (FloPy's `Mf6ListBudget`).
//!
//! The parse follows FloPy's `ListBudget` line by line, including its naming: an entry
//! `WEL` becomes `WEL_IN` and `WEL_OUT`, a second `RCH` becomes `RCH2_IN`, and the totals
//! become `TOTAL_IN`, `TOTAL_OUT`, `IN-OUT` and `PERCENT_DISCREPANCY`. Times come from the
//! DAYS column of the time summary, as FloPy's default `timeunit="days"`.
//!
//! flors keeps each value as the f64 parsed from the printed text; FloPy stores them as
//! float32, so `value as f32` equals FloPy's number.
use super::bytes::{bad, read_file};
use std::io;
use std::path::Path;

/// Rates and cumulative volumes (or masses, or energies) per saved time step.
#[derive(Debug, Clone, Default)]
pub struct ListBudget {
    /// Budget entry names in table order.
    pub entries: Vec<String>,
    /// Rates for this time step: one row per budget, one value per entry.
    pub inc: Vec<Vec<f64>>,
    /// Cumulative amounts: one row per budget, one value per entry.
    pub cum: Vec<Vec<f64>>,
    /// Total time of each budget (NaN when the time summary could not be read).
    pub totim: Vec<f64>,
    /// Time step length of each budget.
    pub tslen: Vec<f64>,
    /// Zero-based (kstp, kper) of each budget.
    pub kstpkper: Vec<(i32, i32)>,
}

/// FloPy's default key for groundwater flow models.
pub const VOLUME_KEY: &str = "VOLUME BUDGET FOR ENTIRE MODEL";

/// One parsed budget table and the line after the last one FloPy read for it.
#[derive(Default)]
struct Table {
    names: Vec<String>,
    inc: Vec<f64>,
    cum: Vec<f64>,
    next: usize,
}

impl ListBudget {
    /// Read the tables whose title contains `key` (e.g. `MASS BUDGET FOR ENTIRE MODEL` for
    /// GWT, `ENERGY BUDGET FOR ENTIRE MODEL` for GWE); `None` uses the GWF volume key.
    pub fn open(path: impl AsRef<Path>, key: Option<&str>) -> io::Result<Self> {
        let b = read_file(path.as_ref())?;
        Self::from_text(&String::from_utf8_lossy(&b), key)
    }

    /// Parse listing file text.
    pub fn from_text(text: &str, key: Option<&str>) -> io::Result<Self> {
        let key = key.unwrap_or(VOLUME_KEY);
        let lines: Vec<&str> = text.lines().collect();
        let mut index = Vec::new();
        for (n, l) in lines.iter().enumerate() {
            if l.contains(key) {
                match ts_sp(l) {
                    Some((ts, sp)) => index.push((ts, sp, n)),
                    None => break,
                }
            }
        }
        let mut out = ListBudget::default();
        let Some(&(_, _, first)) = index.first() else {
            return Ok(out);
        };
        let t = table(&lines, first)
            .map_err(|e| bad(format!("unable to read first budget in list file: {e}")))?;
        out.entries = t.names;
        for &(ts, sp, at) in &index {
            let (inc, cum, next) = match table(&lines, at) {
                Ok(t) => {
                    let (inc, cum) = out.align(&t)?;
                    (inc, cum, t.next)
                }
                // FloPy prints the failure, fills the step with NaN and reads on from the key.
                Err(_) => (
                    vec![f64::NAN; out.entries.len()],
                    vec![f64::NAN; out.entries.len()],
                    at,
                ),
            };
            let summary = (next..lines.len())
                .find(|&i| lines[i].contains("TIME SUMMARY AT END"))
                .unwrap_or(lines.len());
            let (tslen, totim) = time_summary(&lines, summary);
            out.inc.push(inc);
            out.cum.push(cum);
            out.totim.push(totim);
            out.tslen.push(tslen);
            out.kstpkper.push((ts - 1, sp - 1));
        }
        Ok(out)
    }

    fn align(&self, t: &Table) -> io::Result<(Vec<f64>, Vec<f64>)> {
        let mut a = Vec::with_capacity(self.entries.len());
        let mut c = Vec::with_capacity(self.entries.len());
        for e in &self.entries {
            let i = t
                .names
                .iter()
                .position(|n| n == e)
                .ok_or_else(|| bad(format!("budget entry {e} missing from a later table")))?;
            a.push(t.inc[i]);
            c.push(t.cum[i]);
        }
        Ok((a, c))
    }

    /// True when at least one table was found (FloPy's `isvalid`).
    pub fn is_valid(&self) -> bool {
        !self.inc.is_empty()
    }

    /// Column names as FloPy's record array has them: totim, time_step, stress_period, the
    /// entries, then tslen.
    pub fn record_names(&self) -> Vec<String> {
        let mut v: Vec<String> = ["totim", "time_step", "stress_period"]
            .map(String::from)
            .into();
        v.extend(self.entries.iter().cloned());
        v.push("tslen".into());
        v
    }

    /// Rates of one entry over time.
    pub fn incremental(&self, name: &str) -> Option<Vec<f64>> {
        let i = self.entries.iter().position(|e| e == name)?;
        Some(self.inc.iter().map(|r| r[i]).collect())
    }

    /// Cumulative amounts of one entry over time.
    pub fn cumulative(&self, name: &str) -> Option<Vec<f64>> {
        let i = self.entries.iter().position(|e| e == name)?;
        Some(self.cum.iter().map(|r| r[i]).collect())
    }
}

/// Time step and stress period from a line holding `TIME STEP n` and `STRESS PERIOD n`.
fn ts_sp(line: &str) -> Option<(i32, i32)> {
    let l = line.replace([',', '*'], "");
    let after = |s: &str| -> Option<i32> {
        let rest = &l[l.find(s)? + s.len()..];
        let rest = rest
            .split(';')
            .next()?
            .split('#')
            .next()?
            .split("!!")
            .next()?;
        rest.split_whitespace().next()?.parse().ok()
    };
    Some((after("TIME STEP")?, after("STRESS PERIOD")?))
}

/// The budget table starting at line `at`.
fn table(lines: &[&str], at: usize) -> Result<Table, String> {
    let is_budget = |l: &str| l.matches('=').count() == 2;
    let mut n = at;
    while n < lines.len() && !is_budget(lines[n]) {
        n += 1;
    }
    let (mut tag, mut seen): (&str, Vec<(String, usize)>) = ("IN", Vec::new());
    let mut t = Table::default();
    loop {
        let line = *lines
            .get(n)
            .ok_or("end of file found while reading budget")?;
        n += 1;
        if !is_budget(line) {
            if line.to_uppercase().contains("OUT:") {
                tag = "OUT";
                seen.clear();
            }
            continue;
        }
        let (entry, flux, cumu) = budget_line(line).ok_or("could not parse budget line")?;
        let key = if entry.ends_with(tag) {
            if entry.to_uppercase().contains(" - ") {
                entry.replace(' ', "")
            } else {
                entry.replace(' ', "_")
            }
        } else if entry.to_uppercase().contains("PERCENT DISCREPANCY") {
            entry.replace(' ', "_")
        } else {
            let mut e = entry.replace(' ', "_");
            match seen.iter_mut().find(|(s, _)| *s == e) {
                Some((_, count)) => {
                    *count += 1;
                    e = format!("{e}{}", *count + 1);
                }
                None => seen.push((e.clone(), 0)),
            }
            format!("{e}_{tag}")
        };
        let (flux, cumu) = (flux.ok_or("bad rate")?, cumu.ok_or("bad cumulative")?);
        match t.names.iter().position(|k| *k == key) {
            Some(i) => (t.inc[i], t.cum[i]) = (flux, cumu),
            None => {
                t.names.push(key);
                t.inc.push(flux);
                t.cum.push(cumu);
            }
        }
        if entry.to_uppercase() == "PERCENT DISCREPANCY" {
            // FloPy reads one more line before it stops.
            t.next = n + 1;
            return Ok(t);
        }
    }
}

/// Entry name, rate and cumulative amount from `NAME = cumulative   NAME = rate`.
fn budget_line(line: &str) -> Option<(String, Option<f64>, Option<f64>)> {
    let entry = line.trim().split('=').next()?.trim().to_string();
    let line2 = &line[line.find('=')? + 1..];
    let cu = line2.split_whitespace().next()?;
    let fx = line2[line2.find('=')? + 1..].split_whitespace().next()?;
    Some((entry, parse_float(fx), parse_float(cu)))
}

/// A printed number, accepting Fortran's `1.0-100` form (no E for a 3-digit exponent) and NaN.
pub(crate) fn parse_float(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Ok(v) = s.parse::<f64>() {
        return Some(v);
    }
    let nan = s.to_uppercase().contains("NAN").then_some(f64::NAN);
    if !s.is_ascii() {
        return nan;
    }
    let Some(cut) = s.len().checked_sub(4).filter(|&c| c > 0) else {
        return nan;
    };
    let (mant, exp) = s.split_at(cut);
    let exp_ok = exp.starts_with(['+', '-']) && exp[1..].bytes().all(|b| b.is_ascii_digit());
    let mant_ok = mant
        .trim_start_matches(['+', '-'])
        .bytes()
        .any(|b| b.is_ascii_digit());
    if exp_ok && mant_ok && !mant.ends_with('.') {
        if let Ok(v) = format!("{mant}E{exp}").parse::<f64>() {
            return Some(v);
        }
    }
    nan
}

/// (time step length, total time) from the time summary starting at line `at`; NaN for both
/// when any of the three time lines is missing or unreadable, as FloPy does.
fn time_summary(lines: &[&str], at: usize) -> (f64, f64) {
    summary_values(lines, at).unwrap_or((f64::NAN, f64::NAN))
}

fn summary_values(lines: &[&str], at: usize) -> Option<(f64, f64)> {
    let mut n = at;
    let mut ihead = 0;
    let first = loop {
        let l = *lines.get(n)?;
        n += 1;
        ihead += 1;
        if ihead == 2 && !l.contains("SECONDS     MINUTES      HOURS       DAYS        YEARS") {
            break l;
        }
        if l.contains(&"-".repeat(59)) {
            n += 1;
            break *lines.get(n - 1)?;
        }
    };
    let tslen = time_value(first)?;
    // The stress period time is read only so a broken line fails the step, as in FloPy.
    time_value(lines.get(n)?)?;
    let totim = time_value(lines.get(n + 1)?)?;
    Some((tslen, totim))
}

/// The DAYS value of a time summary line; tables without time units have one value at column 45.
fn time_value(line: &str) -> Option<f64> {
    let from = |c: usize| line.chars().skip(c).collect::<String>();
    let raw = from(20);
    let words: Vec<&str> = raw.split_whitespace().collect();
    if words.first().and_then(|w| w.parse::<f64>().ok()).is_some() {
        return words.get(3)?.parse().ok();
    }
    from(45).split_whitespace().next()?.parse().ok()
}
