//! Data access checks: period dictionaries, array layers and records against FloPy.
use flors::{load_simulation, Array, Package, Tok, Value};
use serde_json::Value as J;
use std::path::Path;

/// One flors token against FloPy's value. FloPy keeps a number written in a column that
/// may also name a time series as text ("-50"), and shifts feature numbers
/// (numeric_index columns such as LAK's IFNO) to zero-based and lowercases words
/// (boundname ESTUARY-L2 is estuary-l2); flors keeps both as written.
fn same_tok(t: &Tok, j: &J, one_based: bool) -> bool {
    match (t, j) {
        (Tok::Cell(c), J::Array(a)) => {
            c.len() == a.len() && c.iter().zip(a).all(|(x, y)| y.as_u64() == Some(*x as u64))
        }
        (Tok::Int(i), J::Number(n)) if one_based => n.as_i64() == Some(i - 1),
        (Tok::Int(_) | Tok::Num(_), J::Number(n)) => t.as_f64() == n.as_f64(),
        (Tok::Int(_) | Tok::Num(_), J::String(s)) => s.parse::<f64>().ok() == t.as_f64(),
        (Tok::Str(s), J::String(w)) => s.to_ascii_lowercase() == *w,
        _ => false,
    }
}

/// A flors row against FloPy's; FloPy pads a missing boundname with NaN (null here).
fn same_row(row: &[Tok], want: &[J], one_based: bool) -> bool {
    let used: Vec<&J> = want.iter().take_while(|j| !j.is_null()).collect();
    want[used.len()..].iter().all(J::is_null)
        && row.len() == used.len()
        && row
            .iter()
            .zip(used)
            .enumerate()
            .all(|(i, (t, j))| same_tok(t, j, one_based && i == 0))
}

/// Every saved period list of the six period-data examples: same periods, same rows.
pub fn period_dicts(ex: &Path, fx: &J) -> Vec<String> {
    let mut bad = Vec::new();
    let mut lists = 0;
    for (dir, sfx) in fx.as_object().unwrap() {
        let mut sim = None;
        for mfx in sfx["models"].as_array().unwrap() {
            let Some(periods) = mfx["periods"].as_array() else {
                continue;
            };
            let sim = sim.get_or_insert_with(|| load_simulation(ex.join(dir)).unwrap());
            let m = sim.get_model(mfx["name"].as_str().unwrap()).unwrap();
            for entry in periods {
                let (file, var) = (entry[0].as_str().unwrap(), entry[1].as_str().unwrap());
                let p = m.get_package(file).expect(file);
                let one_based = var == "perioddata" && matches!(p.package_type(), "lak" | "maw");
                lists += 1;
                if let Err(e) = same_dict(p, var, &entry[2], one_based) {
                    bad.push(format!("{dir} {file} {var}: {e}"));
                }
            }
        }
    }
    assert!(lists >= 16, "only {lists} period lists in the fixture");
    eprintln!("{lists} period lists checked against FloPy's get_data()");
    bad
}

/// One package's period dictionary against FloPy's `get_data()`.
pub fn same_dict(p: &Package, var: &str, want: &J, one_based: bool) -> Result<(), String> {
    let got = p.get_period_dict(var);
    let want = want.as_object().unwrap();
    let keys: Vec<String> = got.keys().map(usize::to_string).collect();
    let wkeys: Vec<&String> = want.keys().collect();
    if keys.iter().collect::<Vec<_>>() != wkeys {
        return Err(format!("periods {keys:?}, FloPy {wkeys:?}"));
    }
    for (k, rows) in &got {
        let w = want[&k.to_string()].as_array().unwrap();
        if rows.len() != w.len() {
            return Err(format!(
                "period {k}: {} rows, FloPy {}",
                rows.len(),
                w.len()
            ));
        }
        for (i, (r, wr)) in rows.iter().zip(w).enumerate() {
            if !same_row(r, wr.as_array().unwrap(), one_based) {
                return Err(format!("period {k} row {i}: {r:?}, FloPy {wr}"));
            }
        }
    }
    Ok(())
}

/// Records set from values only, as FloPy's OC arguments, write FloPy's OC file.
pub fn oc_records(want: &str) {
    let mut oc = Package::new("gwf-oc", "m.oc").unwrap();
    oc.set_record("budget_filerecord", vec!["m.cbc".into()])
        .unwrap();
    oc.set_record("head_filerecord", vec!["m.hds".into()])
        .unwrap();
    let fmt: Vec<Tok> = vec!["COLUMNS".into(), Tok::Int(10), "WIDTH".into(), Tok::Int(15)];
    let fmt = [fmt, vec!["DIGITS".into(), Tok::Int(6), "GENERAL".into()]].concat();
    oc.set_record("headprintrecord", fmt).unwrap();
    let save = vec![
        vec!["HEAD".into(), "ALL".into()],
        vec!["BUDGET".into(), "LAST".into()],
    ];
    oc.set_records_in(1, "saverecord", save).unwrap();
    oc.set_records_in(1, "printrecord", vec![vec!["BUDGET".into(), "ALL".into()]])
        .unwrap();
    oc.set_records_in(
        3,
        "saverecord",
        vec![vec!["HEAD".into(), "FREQUENCY".into(), Tok::Int(2)]],
    )
    .unwrap();
    let parsed = flors::load::parse_package("gwf-oc", "m.oc", want, Path::new("."), None).unwrap();
    for (block, name) in [
        (0, "budget_filerecord"),
        (0, "head_filerecord"),
        (0, "headprintrecord"),
        (1, "saverecord"),
        (1, "printrecord"),
        (3, "saverecord"),
    ] {
        let (got, flopy) = if block == 0 {
            (oc.get(name).cloned(), parsed.get(name).cloned())
        } else {
            (
                oc.get_in(block, name).cloned(),
                parsed.get_in(block, name).cloned(),
            )
        };
        assert_eq!(got, flopy, "{name} in block {block}");
    }
    assert_eq!(oc.indices("period"), parsed.indices("period"));
    // Planted: the bare file name, keywords not filled in, must differ from FloPy's record.
    oc.set("head_filerecord", Value::Record(vec!["m.hds".into()]))
        .unwrap();
    assert_ne!(oc.get("head_filerecord"), parsed.get("head_filerecord"));
}

/// Layer getters and setters on a loaded LAYERED array and on a constant.
pub fn layers(ex: &Path) {
    let sim = load_simulation(ex.join("ex-gwf-twri01")).unwrap();
    let mut npf = sim.models[0].get_package("npf").unwrap().clone();
    let ncpl = 15 * 15;
    let k1 = npf.get_array_layer("k", 1, ncpl).unwrap();
    assert_eq!((k1.len(), k1[0], k1[ncpl - 1]), (ncpl, 1.0e-8, 1.0e-8));
    npf.set_array_layer("k", 1, 5, ncpl, Array::Const(2.5))
        .unwrap();
    assert_eq!(npf.get_array_layer("k", 1, ncpl).unwrap()[7], 2.5);
    assert_eq!(npf.get_array_layer("k", 2, ncpl).unwrap()[7], 1.0e-4);
    assert!(npf
        .set_array_layer("k", 5, 5, ncpl, Array::Const(1.0))
        .is_err());
    let mut ic = Package::new("gwf-ic", "m.ic").unwrap();
    ic.set("strt", Array::Const(7.0)).unwrap();
    ic.set_array_layer("strt", 0, 2, 3, Array::Values(vec![1.0, 2.0, 3.0]))
        .unwrap();
    let Some(Value::Array(Array::Layered(ls))) = ic.get("strt") else {
        panic!("strt not made layered");
    };
    assert_eq!(ls[1].values(3), vec![7.0; 3]);
}
