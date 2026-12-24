//! Zone budgets computed in Rust from the budget file, without zbud6: the sums of
//! MODFLOW 6's zbud6 (`utils/zonebudget/src/zone.f90`, `zoneoutput.f90` and `zbud6.f90`),
//! term by term in its order, so each value is the double zbud6 prints.
use super::table::ZoneBudgetTable;
use crate::output::{BudgetData, CellBudgetFile, GrbFile};
use std::io;

/// One row of zbud6's CSV: one zone at one time.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneRow {
    /// Total time.
    pub totim: f64,
    /// Time step, one-based as zbud6 writes it.
    pub kstp: i32,
    /// Stress period, one-based.
    pub kper: i32,
    /// The user's zone number.
    pub zone: i64,
    /// Values in the order of the header after `totim,kstp,kper,zone`.
    pub values: Vec<f64>,
}

/// What zbud6 writes to its CSV file, computed by flors.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneBudgetRun {
    /// Column names as zbud6 writes them: `totim`, `kstp`, `kper`, `zone`, `STO-SS-IN`, ...,
    /// `FROM ZONE 0`, ..., `TO ZONE n`.
    pub header: Vec<String>,
    /// One row per zone and time.
    pub rows: Vec<ZoneRow>,
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

/// A budget term of the first time step, as zbud6 keeps it.
struct Term {
    raw_text: String,
    text: String,
    package: String,
    internal: bool,
}

/// Zone indices: 0 for zone 0, else the position of the zone among the sorted unique
/// nonzero zones, plus one.
fn zone_index(izone: &[i64]) -> (Vec<i64>, Vec<usize>) {
    let mut uniq: Vec<i64> = izone.iter().copied().filter(|&z| z != 0).collect();
    uniq.sort_unstable();
    uniq.dedup();
    let idx = izone
        .iter()
        .map(|z| uniq.binary_search(z).map_or(0, |i| i + 1))
        .collect();
    (uniq, idx)
}

fn add(acc: &mut [f64; 2], q: f64) {
    match q < 0.0 {
        true => acc[1] -= q,
        false => acc[0] += q,
    }
}

/// zbud6's zone budget of `izone` (one zone per cell) from a budget file and, when the
/// file holds FLOW-JA-FACE arrays, the binary grid file.
pub fn compute(
    cbc: &CellBudgetFile,
    grb: Option<&GrbFile>,
    izone: &[i64],
) -> io::Result<ZoneBudgetRun> {
    let h = cbc.headers();
    let Some(first) = h.first() else {
        return Ok(ZoneBudgetRun {
            header: Vec::new(),
            rows: Vec::new(),
        });
    };
    let nterms = h
        .iter()
        .take_while(|x| (x.kstp, x.kper) == (first.kstp, first.kper))
        .count();
    let terms: Vec<Term> = (0..nterms)
        .map(|i| Term {
            raw_text: cbc.raw[i][0].clone(),
            text: h[i].text.clone(),
            package: h[i].paknam2.clone(),
            internal: h[i].text == "FLOW-JA-FACE" && h[i].modelnam == h[i].modelnam2,
        })
        .collect();
    let has_flowja = h[..nterms]
        .iter()
        .any(|x| x.imeth == 1 && x.text == "FLOW-JA-FACE");
    let iaja = match (has_flowja, grb) {
        (true, Some(g)) => Some((
            g.ia().ok_or_else(|| bad("binary grid file has no IA"))?,
            g.ja().ok_or_else(|| bad("binary grid file has no JA"))?,
        )),
        (true, None) => return Err(bad("budget file has FLOW-JA-FACE but no binary grid file")),
        (false, Some(_)) => return Err(bad("binary grid file given, but no FLOW-JA-FACE array")),
        (false, None) => None,
    };
    if let Some((ia, _)) = &iaja {
        if ia.len() != izone.len() + 1 {
            return Err(bad(format!(
                "{} zones for {} cells",
                izone.len(),
                ia.len() - 1
            )));
        }
    }
    let (uniq, iz) = zone_index(izone);
    let nz = uniq.len();
    let zone_of = |n: i32| -> io::Result<usize> {
        let k = usize::try_from(n - 1).map_err(|_| bad(format!("node {n}")))?;
        iz.get(k)
            .copied()
            .ok_or_else(|| bad(format!("node {n} beyond {} cells", iz.len())))
    };
    let mut rows = Vec::new();
    let mut found_chd = false;
    for start in (0..h.len()).step_by(nterms) {
        if start + nterms > h.len() {
            break;
        }
        let mut vbvl = vec![vec![[0.0f64; 2]; nterms]; nz + 1];
        let mut vbznfl = vec![vec![[0.0f64; 2]; nz + 1]; nz + 1];
        let mut ich = vec![0usize; izone.len()];
        let mut flowja: Vec<f64> = Vec::new();
        for (t, term) in terms.iter().enumerate() {
            let hd = &h[start + t];
            if cbc.raw[start + t][0] != term.raw_text || hd.paknam2 != term.package {
                return Err(bad(format!(
                    "expecting {}-{} but found {}-{}",
                    term.package, term.text, hd.paknam2, hd.text
                )));
            }
            let data = cbc.get_record(start + t)?;
            if hd.imeth == 1 && hd.text == "FLOW-JA-FACE" {
                if let BudgetData::Array(v) = &data {
                    flowja.clone_from(v);
                }
            }
            match (&data, term.internal, &iaja) {
                (_, true, Some((ia, ja))) => {
                    if flowja.len() < ja.len() {
                        return Err(bad("internal flows before the FLOW-JA-FACE array"));
                    }
                    for n in 0..izone.len() {
                        for p in ia[n] as usize..ia[n + 1] as usize {
                            let m = ja[p] as usize;
                            if m != n {
                                add(&mut vbznfl[iz[n]][iz[m]], flowja[p]);
                            }
                        }
                    }
                }
                (BudgetData::List(l), true, None) => {
                    for i in 0..l.q.len() {
                        add(
                            &mut vbznfl[zone_of(l.node[i])?][zone_of(l.node2[i])?],
                            l.q[i],
                        );
                    }
                }
                (_, false, _) if hd.text == "CONSTANT HEAD" => {
                    for n in nodes(&data) {
                        let k = usize::try_from(n - 1).map_err(|_| bad(format!("node {n}")))?;
                        *ich.get_mut(k).ok_or_else(|| bad(format!("node {n}")))? = t + 1;
                    }
                    found_chd = true;
                }
                (BudgetData::List(l), false, _) => {
                    for i in 0..l.q.len() {
                        add(&mut vbvl[zone_of(l.node[i])?][t], l.q[i]);
                    }
                }
                (BudgetData::Array(v), false, _) => {
                    for (i, &q) in v.iter().enumerate() {
                        add(&mut vbvl[zone_of(i as i32 + 1)?][t], q);
                    }
                }
                (BudgetData::Array(_), true, None) => {
                    unreachable!("an array FLOW-JA-FACE needs IA and JA")
                }
            }
        }
        if let (true, Some((ia, ja))) = (found_chd, &iaja) {
            for n in 0..izone.len() {
                for p in ia[n] as usize..ia[n + 1] as usize {
                    let m = ja[p] as usize;
                    if ich[n] == 0 || m == n || ich[m] > 0 {
                        continue;
                    }
                    add(&mut vbvl[iz[n]][ich[n] - 1], flowja[p]);
                }
            }
        }
        let hd = &h[start + nterms - 1];
        for z in 1..=nz {
            let mut values = Vec::new();
            for side in [0, 1] {
                let open = terms.iter().enumerate().filter(|(_, x)| !x.internal);
                values.extend(open.map(|(t, _)| vbvl[z][t][side]));
            }
            for side in [0, 1] {
                values.extend((0..=nz).map(|z2| if z2 == z { 0.0 } else { vbznfl[z][z2][side] }));
            }
            rows.push(ZoneRow {
                totim: hd.totim,
                kstp: hd.kstp,
                kper: hd.kper,
                zone: uniq[z - 1],
                values,
            });
        }
    }
    Ok(ZoneBudgetRun {
        header: header(&terms, &uniq),
        rows,
    })
}

/// The one-based cells of a record: list nodes, or every cell of an array.
fn nodes(d: &BudgetData) -> Vec<i32> {
    match d {
        BudgetData::List(l) => l.node.clone(),
        BudgetData::Array(v) => (1..=v.len() as i32).collect(),
    }
}

/// zbud6's CSV header. A term whose text appears twice is prefixed by its package name.
fn header(terms: &[Term], uniq: &[i64]) -> Vec<String> {
    let mut out: Vec<String> = ["totim", "kstp", "kper", "zone"].map(String::from).to_vec();
    for side in ["IN", "OUT"] {
        for (i, t) in terms.iter().enumerate() {
            if t.internal {
                continue;
            }
            let twice = terms
                .iter()
                .enumerate()
                .any(|(j, u)| j != i && u.raw_text == t.raw_text);
            let prefix = match twice && !t.package.is_empty() {
                true => format!("{}-", t.package),
                false => String::new(),
            };
            out.push(format!("{prefix}{}-{side}", t.text));
        }
    }
    let zones: Vec<i64> = std::iter::once(0).chain(uniq.iter().copied()).collect();
    for side in ["FROM", "TO"] {
        out.extend(zones.iter().map(|z| format!("{side} ZONE {z}")));
    }
    out
}

impl ZoneBudgetRun {
    /// The CSV text with every number in Rust's shortest round-trip form, so reading it
    /// back gives the same doubles.
    pub fn to_csv(&self) -> String {
        let mut s = self.header.join(",");
        s.push('\n');
        for r in &self.rows {
            let mut f = vec![
                format!("{:?}", r.totim),
                r.kstp.to_string(),
                r.kper.to_string(),
                r.zone.to_string(),
            ];
            f.extend(r.values.iter().map(|v| format!("{v:?}")));
            s.push_str(&f.join(","));
            s.push('\n');
        }
        s
    }

    /// FloPy's zone budget table of these numbers, as `get_budget` reads zbud6's CSV.
    pub fn table(&self, aliases: &[(i64, String)]) -> io::Result<ZoneBudgetTable> {
        ZoneBudgetTable::from_csv_text(&self.to_csv(), aliases)
    }
}
