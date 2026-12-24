//! Picking terms and zones from a zone budget table, and net budgets: FloPy's
//! `_get_budget`, `_clean_budget_names` and `_compute_net_budget`.
use super::table::{ZbRecord, ZoneBudgetTable};
use std::io;

/// A zone asked for by number (looked up in the zone names) or by field name.
#[derive(Debug, Clone, PartialEq)]
pub enum Zone {
    /// Zone number, e.g. 2 for `ZONE_2`.
    Num(i64),
    /// Field name, e.g. `ZONE_2` or an alias.
    Name(String),
}

fn missing(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, msg)
}

const MASS_BALANCE: [&str; 4] = ["TOTAL_IN", "TOTAL_OUT", "IN-OUT", "PERCENT_DISCREPANCY"];

fn is_in(n: &str) -> bool {
    n.starts_with("FROM_") || n.ends_with("_IN")
}

fn is_out(n: &str) -> bool {
    n.starts_with("TO_") || n.ends_with("_OUT")
}

/// `STO_SS_IN` and `STO_SS_OUT` to `STO_SS`; `FROM_ZONE_1` and `TO_ZONE_1` to `ZONE_1`.
fn net_name(n: &str) -> String {
    let parts: Vec<&str> = n.split('_').collect();
    match n.ends_with("_IN") || n.ends_with("_OUT") {
        true => parts[..parts.len() - 1].join("_"),
        false => parts[1..].join("_"),
    }
}

impl ZoneBudgetTable {
    fn has_name(&self, n: &str) -> bool {
        self.records.iter().any(|r| r.name == n)
    }

    /// FloPy's `_clean_budget_names`: a bare term such as `ZONE_1` stands for
    /// `FROM_ZONE_1` and `TO_ZONE_1`; names the table lacks are dropped.
    pub fn clean_names(&self, names: &[&str]) -> Vec<String> {
        let mut out = Vec::new();
        for &n in names {
            if MASS_BALANCE.contains(&n) {
                out.push(n.to_string());
            } else if !is_in_or_out_word(n) {
                let up = n.to_uppercase();
                for w in [format!("FROM_{up}"), format!("TO_{up}")] {
                    if self.has_name(&w) {
                        out.push(w);
                    }
                }
            } else if self.has_name(n) {
                out.push(n.to_string());
            }
        }
        out
    }

    /// FloPy's `_compute_net_budget`: IN minus OUT, pairing the IN and OUT rows in file
    /// order, for the zones of `zone_names`.
    pub fn net(&self, zone_names: &[(i64, String)]) -> io::Result<ZoneBudgetTable> {
        let fields: Vec<String> = zone_names.iter().map(|(_, n)| n.clone()).collect();
        let picked = self.pick(&fields, |_| true)?;
        let ins: Vec<&ZbRecord> = picked.records.iter().filter(|r| is_in(&r.name)).collect();
        let outs: Vec<&ZbRecord> = picked.records.iter().filter(|r| is_out(&r.name)).collect();
        if ins.len() != outs.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} IN rows and {} OUT rows", ins.len(), outs.len()),
            ));
        }
        let records = ins
            .iter()
            .zip(&outs)
            .map(|(i, o)| ZbRecord {
                name: net_name(&i.name),
                values: i.values.iter().zip(&o.values).map(|(a, b)| a - b).collect(),
                ..(*i).clone()
            })
            .collect();
        Ok(ZoneBudgetTable {
            has_totim: self.has_totim,
            zone_names: fields,
            records,
        })
    }

    /// The records `keep` accepts, with only the zone fields `fields`, in that order.
    fn pick(&self, fields: &[String], mut keep: impl FnMut(&ZbRecord) -> bool) -> io::Result<Self> {
        let at = fields
            .iter()
            .map(|f| {
                let i = self.zone_names.iter().position(|z| z == f);
                i.ok_or_else(|| missing(format!("no field of name {f}")))
            })
            .collect::<io::Result<Vec<usize>>>()?;
        let records = self
            .records
            .iter()
            .filter(|r| keep(r))
            .map(|r| ZbRecord {
                values: at.iter().map(|&i| r.values[i]).collect(),
                ..r.clone()
            })
            .collect();
        Ok(ZoneBudgetTable {
            has_totim: self.has_totim,
            zone_names: fields.to_vec(),
            records,
        })
    }

    /// FloPy's `get_budget` on this table: terms `names` (all when None), zones `zones`
    /// (all of `zone_names` when None), and IN minus OUT when `net`.
    pub fn select(
        &self,
        zone_names: &[(i64, String)],
        names: Option<&[&str]>,
        zones: Option<&[Zone]>,
        net: bool,
    ) -> io::Result<ZoneBudgetTable> {
        self.selection(zone_names, names, zones, net)?.apply()
    }

    /// What [`ZoneBudgetTable::select`] picks, before picking: the table it picks from
    /// (this one, or its net budget), the zone fields and the rows kept. FloPy indexes its
    /// record array the same way, `base[fields][keep]`.
    pub fn selection(
        &self,
        zone_names: &[(i64, String)],
        names: Option<&[&str]>,
        zones: Option<&[Zone]>,
        net: bool,
    ) -> io::Result<ZbSelection> {
        let fields: Vec<String> = match zones {
            None => zone_names.iter().map(|(_, n)| n.clone()).collect(),
            Some(zs) => zs
                .iter()
                .map(|z| match z {
                    Zone::Name(n) => Ok(n.clone()),
                    Zone::Num(k) => zone_names
                        .iter()
                        .find(|(z, _)| z == k)
                        .map(|(_, n)| n.clone())
                        .ok_or_else(|| missing(format!("zone {k} is not in the zone file"))),
                })
                .collect::<io::Result<_>>()?,
        };
        let cleaned = names.map(|n| self.clean_names(n));
        if !net {
            let keep = match &cleaned {
                None => vec![true; self.records.len()],
                Some(c) => self.records.iter().map(|r| c.contains(&r.name)).collect(),
            };
            let base = self.clone();
            return Ok(ZbSelection { base, fields, keep });
        }
        let names = cleaned.unwrap_or_else(|| {
            let all = self.record_names();
            self.clean_names(&all.iter().map(String::as_str).collect::<Vec<_>>())
        });
        let (mut seen, mut both) = (Vec::new(), Vec::new());
        for n in &names {
            let i = net_name(n);
            if seen.contains(&i) {
                both.push(i);
            } else {
                seen.push(i);
            }
        }
        let base = self.net(zone_names)?;
        let keep = base
            .records
            .iter()
            .map(|r| both.contains(&r.name))
            .collect();
        Ok(ZbSelection { base, fields, keep })
    }
}

/// A zone budget selection: rows `keep` of `base`, with the zone fields `fields`.
#[derive(Debug, Clone, PartialEq)]
pub struct ZbSelection {
    /// The table picked from, with all its zone fields.
    pub base: ZoneBudgetTable,
    /// Zone fields asked for, in order.
    pub fields: Vec<String>,
    /// One flag per row of `base`.
    pub keep: Vec<bool>,
}

impl ZbSelection {
    /// The picked table.
    pub fn apply(&self) -> io::Result<ZoneBudgetTable> {
        let mut flags = self.keep.iter();
        self.base
            .pick(&self.fields, |_| *flags.next().unwrap_or(&false))
    }
}

fn is_in_or_out_word(n: &str) -> bool {
    n.starts_with("FROM_") || n.starts_with("TO_") || n.ends_with("_IN") || n.ends_with("_OUT")
}
