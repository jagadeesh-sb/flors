//! Writing checks: OBS continuous and TAS time blocks, required variables and defaults.
use flors::load::parse_package;
use flors::{Array, Package, Simulation, Tok, Value};
use serde_json::Value as J;
use std::path::Path;

/// The words of a file without comments; numbers by value, so `0.50000000` is `0.5`.
pub fn words(text: &str) -> Vec<String> {
    let line = |l: &str| l.split('#').next().unwrap_or("").to_string();
    let word = |w: &str| match w.parse::<f64>() {
        Ok(x) => format!("{x:?}"),
        Err(_) => w.to_ascii_uppercase(),
    };
    text.lines()
        .flat_map(|l| line(l).split_whitespace().map(word).collect::<Vec<_>>())
        .collect()
}

/// FloPy's `continuous={...}` OBS file and TAS file with times 0, 0.5 and 2.25.
pub fn obs_tas(fx: &J) {
    let mut obs = Package::new("utl-obs", "m.obs").unwrap();
    obs.set("digits", 10i64).unwrap();
    let row = |n: &str, t: &str, c: Vec<usize>| vec![Tok::from(n), Tok::from(t), Tok::Cell(c)];
    obs.add_continuous(
        "drawdown.csv",
        false,
        vec![row("d1", "DRAWDOWN", vec![0, 1, 0])],
    )
    .unwrap();
    let heads = vec![
        row("h1", "HEAD", vec![0, 0, 0]),
        row("h2", "HEAD", vec![0, 1, 1]),
    ];
    obs.add_continuous("heads.csv", false, heads).unwrap();
    assert_eq!(words(&obs.render()), words(fx["obs"].as_str().unwrap()));
    assert_eq!(obs.continuous_files(), ["drawdown.csv", "heads.csv"]);
    let mut tas = Package::new("utl-tas", "m.rch.tas").unwrap();
    tas.set_record("time_series_namerecord", vec!["rcharray".into()])
        .unwrap();
    tas.set_record("interpolation_methodrecord", vec!["linear".into()])
        .unwrap();
    // Out of order on purpose: blocks must still be written in time order.
    for (t, v) in [(2.25, 0.001), (0.0, 0.002), (0.5, 0.003)] {
        tas.set_at_time(t, "tas_array", Array::Const(v)).unwrap();
    }
    assert_eq!(tas.times("time"), [0.0, 0.5, 2.25]);
    assert_eq!(words(&tas.render()), words(fx["tas"].as_str().unwrap()));
    let back = parse_package("utl-tas", "m.rch.tas", &tas.render(), Path::new("."), None).unwrap();
    assert_eq!(back.times("time"), [0.0, 0.5, 2.25]);
}

/// A loaded TAS whose first time is written `0` (read as a whole number) still gets a new
/// time between the others, and is written in time order.
pub fn loaded_whole_number_times() {
    let text = "BEGIN attributes\n NAME r\n METHOD linear\nEND attributes\nBEGIN time 0\n CONSTANT 1.0\nEND time\nBEGIN time 1.5\n CONSTANT 2.0\nEND time\n";
    let mut tas = parse_package("utl-tas", "r.tas", text, Path::new("."), None).unwrap();
    tas.set_at_time(0.75, "tas_array", Array::Const(3.0))
        .unwrap();
    let back = parse_package("utl-tas", "r.tas", &tas.render(), Path::new("."), None).unwrap();
    assert_eq!(back.times("time"), [0.0, 0.75, 1.5]);
}

fn small(ws: &Path, nrow: bool) -> Simulation {
    let mut sim = Simulation::new("s", ws).unwrap();
    sim.tdis.set("nper", 1i64).unwrap();
    let pd = Value::Rows(vec![vec![Tok::Num(1.0), Tok::Int(1), Tok::Num(1.0)]]);
    sim.tdis.set("perioddata", pd).unwrap();
    sim.add_solution("ims", &["m"]).unwrap();
    let m = sim.add_model("gwf", "m").unwrap();
    let dis = m.add("dis").unwrap();
    dis.set("nlay", 1i64).unwrap().set("ncol", 2i64).unwrap();
    if nrow {
        dis.set("nrow", 2i64).unwrap();
    }
    for (k, v) in [("delr", 1.0), ("delc", 1.0), ("top", 1.0), ("botm", 0.0)] {
        dis.set(k, Array::Const(v)).unwrap();
    }
    sim
}

/// DIS without NROW is refused and nothing is written; with NROW it is written.
pub fn missing_nrow_refused(ws: &Path) {
    let err = small(ws, false).write().unwrap_err().to_string();
    assert!(err.contains("nrow"), "{err}");
    assert!(
        !ws.exists(),
        "a refused write left files in {}",
        ws.display()
    );
    assert_eq!(
        small(ws, false).models[0].packages[0].missing_required(),
        ["nrow"]
    );
    small(ws, true).write().unwrap();
    assert!(ws.join("m.dis").exists());
    let mut tdis = Package::new("sim-tdis", "s.tdis").unwrap();
    assert_eq!(tdis.missing_required(), ["nper", "perioddata"]);
    tdis.fill_defaults();
    assert!(tdis.missing_required().is_empty());
}

/// Packages built with defaults only equal the files FloPy writes for the same packages.
pub fn defaults(fx: &J) -> Vec<String> {
    let files = fx["files"].as_object().unwrap();
    assert!(
        files.len() >= 26,
        "only {} FloPy default files",
        files.len()
    );
    let mut bad = Vec::new();
    for (comp, text) in files {
        let mut p = Package::new(comp, "x").unwrap();
        p.fill_defaults();
        let mut ours = words(&p.render());
        // The flors writer adds MAXBOUND 1 to an array-grid package (CHDG, WELG, ...)
        // with no list rows; FloPy leaves the dimensions block out. MODFLOW 6 reads both.
        let extra = [
            "BEGIN",
            "DIMENSIONS",
            "MAXBOUND",
            "1.0",
            "END",
            "DIMENSIONS",
        ];
        if let Some(i) = ours.windows(6).position(|w| w == extra) {
            if !text.as_str().unwrap().contains("MAXBOUND") {
                ours.drain(i..i + 6);
            }
        }
        if ours != words(text.as_str().unwrap()) {
            bad.push(format!(
                "{comp}:\n{}\nFloPy:\n{}",
                p.render(),
                text.as_str().unwrap()
            ));
        }
    }
    // Planted: one default changed (NROW 3) must not match FloPy's DIS.
    let mut dis = Package::new("gwf-dis", "x").unwrap();
    dis.set("nrow", 3i64).unwrap();
    dis.fill_defaults();
    assert_ne!(
        words(&dis.render()),
        words(files["gwf-dis"].as_str().unwrap())
    );
    bad
}
