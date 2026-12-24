//! Public surface: zone budgets (`flors::zonebudget`, FloPy's `ZoneBudget6`), checked
//! against FloPy 3.12.0 and MODFLOW 6's zbud6.
//!
//! Each case runs one official example (DIS, DISV, DISU), sets up the same zones FloPy
//! used in `scripts/fixtures_zonbud.py` through `model_output(..).zonebudget(..)`, and
//! checks: the zone and name files equal FloPy's text; zbud6 run on flors' files and on
//! FloPy's files writes the same bytes; and the budget tables equal FloPy's
//! `get_budget`, bit for bit, whenever zbud6 wrote the CSV bytes FloPy read.
#[path = "fixtures/zonbud/checks.rs"]
mod checks;
#[path = "fixtures/zonbud/direct.rs"]
mod direct;
#[path = "fixtures/need.rs"]
mod need;

use checks::*;
use flors::load_simulation;
use flors::zonebudget::{ZoneBudget6, ZoneBudgetTable, ZoneFile6};
use serde_json::Value as J;
use std::path::Path;

const OUTPUTS: [&str; 2] = ["zonebud.csv", "zonebud.lst"];

/// flors' zone budget for one fixture zone set, written in `ws`.
fn flors_zone_budget(ws: &Path, model: &str, set: &J) -> ZoneBudget6 {
    let sim = load_simulation(ws).unwrap();
    let out = sim.model_output(model).unwrap();
    let shape: Vec<usize> = set["shape"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_u64().unwrap() as usize)
        .collect();
    let n = shape.iter().product();
    let mut zb = out
        .zonebudget(zones(set["pattern"].as_str().unwrap(), n), shape)
        .unwrap()
        .expect("the model saves a budget file");
    let aliases: Vec<(i64, &str)> = set["aliases"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.parse().unwrap(), v.as_str().unwrap()))
        .collect();
    let z = zb.zon.as_mut().unwrap();
    assert!(z.set_aliases(&aliases).is_empty());
    zb.write_input(20).unwrap();
    zb
}

/// FloPy's zone and name files, as FloPy wrote them, beside a copy of the budget and grid
/// files in their own folder.
fn flopy_inputs(ws: &Path, case: &str, set: &J, grid: &[String]) -> std::path::PathBuf {
    let dir = scratch(&format!("{case}_flopy"));
    for f in grid {
        std::fs::copy(ws.join(f), dir.join(f)).unwrap();
    }
    std::fs::write(dir.join("zonebud.zon"), set["zon"].as_str().unwrap()).unwrap();
    std::fs::write(dir.join("zonebud.zbnam"), set["nam"].as_str().unwrap()).unwrap();
    dir
}

fn run(zbud6: &Path, dir: &Path) {
    let zb = ZoneBudget6::new("zonebud", dir, &zbud6.to_string_lossy(), ".zbnam");
    let (ok, lines) = zb.run_model(None, None, true).unwrap();
    assert!(
        ok,
        "zbud6 failed in {}: {}",
        dir.display(),
        lines.join("\n")
    );
}

/// The files the name file names after ZON, read back from it.
fn named_files(nam: &str) -> Vec<String> {
    nam.lines()
        .filter_map(|l| {
            l.split_whitespace()
                .collect::<Vec<_>>()
                .get(1)
                .map(|s| s.to_string())
        })
        .filter(|f| f != "ZONEBUDGET" && f != "zonebud.zon")
        .collect()
}

/// Every check of one case; returns how many comparisons were made.
fn check_case(case: &str) -> usize {
    let (Some(mf6), Some(ex)) = (need::mf6(), need::examples()) else {
        return 0;
    };
    let Some(zbud6) = zbud6() else {
        return 0;
    };
    let fx = fixture(case);
    let ws = run_example(&fx, &ex, &mf6, case);
    let model = fx["model"].as_str().unwrap();
    let mut checked = 0;
    for (k, set) in fx["zone_sets"].as_array().unwrap().iter().enumerate() {
        let mut zb = flors_zone_budget(&ws, model, set);
        let zon = std::fs::read_to_string(ws.join("zonebud.zon")).unwrap();
        let nam = std::fs::read_to_string(ws.join("zonebud.zbnam")).unwrap();
        same_text("zone file", &zon, &set["zon"]).unwrap();
        same_text("name file", &nam, &set["nam"]).unwrap();
        run(&zbud6, &ws);
        let theirs = flopy_inputs(&ws, &format!("{case}{k}"), set, &named_files(&nam));
        run(&zbud6, &theirs);
        same_outputs(&ws, &theirs, &OUTPUTS).unwrap();
        let csv = std::fs::read(ws.join("zonebud.csv")).unwrap();
        let exact = same_bytes("zbud6 CSV", &csv, &set["csv"]).is_ok();
        if cfg!(windows) {
            same_bytes("zbud6 CSV", &csv, &set["csv"]).unwrap();
            let lst = std::fs::read(ws.join("zonebud.lst")).unwrap();
            same_bytes("zbud6 listing", &lst, &set["lst"]).unwrap();
        } else if !exact {
            eprintln!("{case}: zbud6 wrote other CSV bytes than on Windows; values not compared");
        }
        for (what, sel) in set["budgets"].as_object().unwrap() {
            let a = args(&sel["args"]);
            let names: Option<Vec<&str>> = a
                .names
                .as_ref()
                .map(|n| n.iter().map(String::as_str).collect());
            let t = zb
                .get_budget(None, names.as_deref(), a.zones.as_deref(), a.net)
                .unwrap();
            same_table(&t, &sel["table"], exact)
                .unwrap_or_else(|e| panic!("{case} {k} {what}: {e}"));
            checked += 1;
        }
        checked += 4;
    }
    eprintln!("{case}: {checked} comparisons with FloPy 3.12.0 and zbud6 passed");
    checked
}

#[test]
fn dis_zone_budget_matches_flopy() {
    check_case("dis");
}

#[test]
fn disv_zone_budget_matches_flopy() {
    check_case("disv");
}

#[test]
fn disu_zone_budget_matches_flopy() {
    check_case("disu");
}

#[test]
fn zone_budget_tests_fail_without_mf6() {
    need::fail_unless_skips_allowed(&["disv_zone_budget_matches_flopy"]);
}

/// Planted faults: one changed zone, one changed name file entry, one changed CSV byte
/// and one changed table value must each fail the checks above.
#[test]
fn changed_files_or_values_fail_the_checks() {
    let fx = fixture("disv");
    let set = &fx["zone_sets"][0];
    let want_zon = set["zon"].as_str().unwrap().replace("\r\n", "\n");
    let mut z = ZoneFile6::new(zones("mod3", 121), vec![1, 121]).unwrap();
    assert_eq!(z.render(20).unwrap(), want_zon);
    z.izone[60] = 2;
    assert!(same_text("zone file", &z.render(20).unwrap(), &set["zon"]).is_err());
    let nam = set["nam"].as_str().unwrap().replace(".cbc", ".bud");
    assert!(same_text("name file", &nam, &set["nam"]).is_err());
    let text = "totim,kstp,kper,zone,A-IN,A-OUT\n1.0,1,1,1,2.5,1.0\n1.0,1,1,2,0.0,3.0\n";
    let mut bytes = text.as_bytes().to_vec();
    let want =
        serde_json::json!({"n": bytes.len(), "hash": fnv(bytes.iter().map(|&b| u64::from(b)))});
    assert!(same_bytes("csv", &bytes, &want).is_ok());
    bytes[40] ^= 1;
    assert!(same_bytes("csv", &bytes, &want).is_err());
    let t = ZoneBudgetTable::from_csv_text(text, &[]).unwrap();
    let want = table_fixture(&t);
    assert_eq!(same_table(&t, &want, true), Ok(()));
    let mut changed = t.clone();
    changed.records[1].values[0] += 1e-12;
    assert!(same_table(&changed, &want, true).is_err());
    assert!(same_table(&changed, &want, false).is_ok());
    let mut renamed = t.clone();
    renamed.records[0].name = "B_IN".into();
    assert!(same_table(&renamed, &want, false).is_err());
    let mut shorter = t;
    shorter.records.pop();
    assert!(same_table(&shorter, &want, false).is_err());
}

/// A fixture table built the way scripts/fixtures_zonbud.py builds one.
fn table_fixture(t: &ZoneBudgetTable) -> J {
    let h =
        |v: Vec<f64>| serde_json::json!({"n": v.len(), "hash": fnv(v.iter().map(|x| x.to_bits()))});
    let names: Vec<&str> = t.records.iter().map(|r| r.name.as_str()).collect();
    let b = names.join("\n");
    let mut zones = serde_json::Map::new();
    for z in &t.zone_names {
        zones.insert(z.clone(), h(t.zone(z).unwrap()));
    }
    let mut fields = vec!["totim", "time_step", "stress_period", "name"];
    fields.extend(t.zone_names.iter().map(String::as_str));
    serde_json::json!({
        "fields": fields,
        "names": {"n": b.len(), "hash": fnv(b.bytes().map(u64::from))},
        "totim": h(t.records.iter().map(|r| r.totim).collect()),
        "time_step": h(t.records.iter().map(|r| r.time_step as f64).collect()),
        "stress_period": h(t.records.iter().map(|r| r.stress_period as f64).collect()),
        "zones": zones,
    })
}

/// zbud6 on a changed zone writes other output: the byte comparison of runs can fail.
#[test]
fn changed_zone_changes_zbud6_output() {
    let (Some(mf6), Some(ex)) = (need::mf6(), need::examples()) else {
        return;
    };
    let Some(zbud6) = zbud6() else {
        return;
    };
    let fx = fixture("disv");
    let ws = run_example(&fx, &ex, &mf6, "disv_planted");
    let set = &fx["zone_sets"][0];
    let mut zb = flors_zone_budget(&ws, fx["model"].as_str().unwrap(), set);
    let grid = named_files(&zb.name_file_text().unwrap());
    let theirs = flopy_inputs(&ws, "disv_planted", set, &grid);
    run(&zbud6, &theirs);
    zb.zon.as_mut().unwrap().izone[60] = 2;
    zb.write_input(20).unwrap();
    run(&zbud6, &ws);
    assert!(same_outputs(&ws, &theirs, &["zonebud.csv"]).is_err());
}

/// IZONE LAYERED, which FloPy does not write, gives zbud6 the same zones: its CSV equals
/// the one FloPy's single array gave, on the DIS and DISV examples. A DISU grid has no
/// layers, so LAYERED is refused before anything is written.
#[test]
fn layered_zones_give_flopys_budget() {
    let (Some(mf6), Some(ex)) = (need::mf6(), need::examples()) else {
        return;
    };
    let Some(zbud6) = zbud6() else {
        return;
    };
    for case in ["dis", "disv"] {
        let fx = fixture(case);
        let ws = run_example(&fx, &ex, &mf6, &format!("{case}_layered"));
        let set = &fx["zone_sets"][1];
        let mut zb = flors_zone_budget(&ws, fx["model"].as_str().unwrap(), set);
        zb.zon.as_mut().unwrap().layered = true;
        zb.write_input(20).unwrap();
        let zon = std::fs::read_to_string(ws.join("zonebud.zon")).unwrap();
        let nlay = set["shape"][0].as_u64().unwrap() as usize;
        assert_eq!(zon.matches("INTERNAL").count(), nlay, "{case}");
        assert!(zon.contains("  IZONE LAYERED\n"), "{case}");
        run(&zbud6, &ws);
        let csv = std::fs::read(ws.join("zonebud.csv")).unwrap();
        if cfg!(windows) {
            same_bytes(case, &csv, &set["csv"]).unwrap();
        }
        let flat = flopy_inputs(
            &ws,
            &format!("{case}_flat"),
            set,
            &named_files(&zb.name_file_text().unwrap()),
        );
        run(&zbud6, &flat);
        same_outputs(&ws, &flat, &["zonebud.csv"]).unwrap();
    }
    let mut z = ZoneFile6::new(vec![1; 4], vec![4]).unwrap();
    z.layered = true;
    assert!(z.render(20).is_err());
}

/// FloPy's rules where no run is needed: line length, zone names and aliases, file kinds,
/// relative paths, and CSV quirks (a trailing comma, a repeated column).
#[test]
fn zone_file_and_table_rules_follow_flopy() {
    let mut z = ZoneFile6::new(vec![0, 2, 5, 2, 0, 5], vec![2, 3]).unwrap();
    assert_eq!(
        z.render(4).unwrap(),
        "BEGIN DIMENSIONS\n    NCELLS  6\nEND DIMENSIONS\n\nBEGIN GRIDDATA\n  IZONE\n  \
         INTERNAL FACTOR 1 IPRN 0\n  0  2  5  2\n  0  5\nEND GRIDDATA\n"
    );
    assert!(z.render(0).is_err());
    z.layered = true;
    assert!(z.render(4).unwrap().ends_with(
        "  IZONE LAYERED\n  INTERNAL FACTOR 1 IPRN 0\n  0  2  5\n  INTERNAL FACTOR 1 IPRN 0\n  2  0  5\nEND GRIDDATA\n"
    ));
    assert_eq!(z.allzones(), vec![2, 5]);
    assert_eq!(z.set_aliases(&[(5, "far  east"), (7, "none")]), vec![7]);
    assert_eq!(
        z.zone_names(),
        vec![(2, "ZONE_2".into()), (5, "far_east".into())]
    );
    assert!(ZoneFile6::new(vec![1, 2], vec![3]).is_err());
    let mut zb = ZoneBudget6::new("zb", ".", "zbud6", "zbnam");
    assert_eq!(zb.extension, ".zbnam");
    assert!(zb.add_package("wel", "x.cbc").is_err());
    assert!(zb.add_package("cbc", "no such file.cbc").is_err());
    zb.add_zone_file(z);
    zb.change_model_name("other");
    assert_eq!(zb.zon.as_ref().unwrap().filename, "other.zon");
    let ws = std::env::current_dir().unwrap();
    let rel = flors::zonebudget::relpath(&ws.join("a").join("b.cbc"), &ws.join("c"));
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(rel.unwrap(), format!("..{sep}a{sep}b.cbc"));
    let text = "totim,kstp,kper,zone,A-IN,A-IN,FROM ZONE 0\n2.0,3,1,1,1.0,4.0,5.0,\n";
    let t = ZoneBudgetTable::from_csv_text(text, &[(1, "west".into())]).unwrap();
    assert_eq!(t.zone_names, vec!["west"]);
    let names: Vec<&str> = t.records.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["A_IN", "FROM_ZONE_0"]);
    assert_eq!(t.records[0].values, vec![4.0]);
    assert_eq!((t.records[0].time_step, t.records[0].stress_period), (2, 0));
    assert!(ZoneBudgetTable::from_csv_text("totim,kstp\n1,2,3,4\n", &[]).is_err());
}

/// flors' own zone budget, computed from the budget and grid files without zbud6, gives
/// every number zbud6 prints, to all its digits, on the three examples and both zone sets.
#[test]
fn computed_budget_matches_zbud6() {
    let (Some(mf6), Some(ex)) = (need::mf6(), need::examples()) else {
        return;
    };
    let Some(zbud6) = zbud6() else {
        return;
    };
    let mut total = 0;
    for case in ["dis", "disv", "disu"] {
        let fx = fixture(case);
        let ws = run_example(&fx, &ex, &mf6, &format!("{case}_direct"));
        for set in fx["zone_sets"].as_array().unwrap() {
            let zb = flors_zone_budget(&ws, fx["model"].as_str().unwrap(), set);
            run(&zbud6, &ws);
            let csv = std::fs::read_to_string(ws.join("zonebud.csv")).unwrap();
            let ours = zb.compute_budget().unwrap();
            total += direct::same_as_zbud6(&ours, &csv).unwrap_or_else(|e| panic!("{case}: {e}"));
        }
    }
    eprintln!("{total} numbers computed by flors equal zbud6's to the digits it prints");
}

/// Planted faults: a value off by one part in 10^13, a renamed column and a lost row
/// fail the comparison with zbud6's text.
#[test]
fn changed_computed_budget_fails_against_zbud6() {
    assert!(direct::same_digits(6881.378069183484, "6881.378069183484"));
    assert!(direct::same_digits(0.0, ".000000000000000"));
    assert!(direct::same_digits(1.234e-5, "0.1234000000000000E-04"));
    assert!(!direct::same_digits(
        6881.378069183484 * (1.0 + 1e-13),
        "6881.378069183484"
    ));
    assert!(!direct::same_digits(-1.0, "1.000000000000000"));
    let run = flors::zonebudget::ZoneBudgetRun {
        header: ["totim", "kstp", "kper", "zone", "A-IN"]
            .map(String::from)
            .to_vec(),
        rows: vec![flors::zonebudget::ZoneRow {
            totim: 1.0,
            kstp: 1,
            kper: 1,
            zone: 2,
            values: vec![0.5],
        }],
    };
    let csv = "totim,kstp,kper,zone,A-IN\n1.000000000000000,1,1,2,.5000000000000000\n";
    assert_eq!(direct::same_as_zbud6(&run, csv), Ok(2));
    let mut off = run.clone();
    off.rows[0].values[0] = 0.5 * (1.0 + 1e-13);
    assert!(direct::same_as_zbud6(&off, csv).is_err());
    let mut renamed = run.clone();
    renamed.header[4] = "B-IN".into();
    assert!(direct::same_as_zbud6(&renamed, csv).is_err());
    let mut lost = run;
    lost.rows.clear();
    assert!(direct::same_as_zbud6(&lost, csv).is_err());
}

/// A relative program path is taken from the caller's folder, as FloPy takes it, though
/// zbud6 runs in the zone budget folder (zbud6 starts, then stops on the empty name file).
#[test]
fn relative_program_path_is_from_the_callers_folder() {
    let Some(zbud6) = zbud6() else {
        return;
    };
    let ws = scratch("relative_program");
    std::fs::write(
        ws.join("zonebud.zbnam"),
        "BEGIN ZONEBUDGET\nEND ZONEBUDGET\n",
    )
    .unwrap();
    let rel = flors::zonebudget::relpath(&zbud6, &std::env::current_dir().unwrap()).unwrap();
    let zb = ZoneBudget6::new("zonebud", &ws, &rel, ".zbnam");
    let (_, lines) = zb.run_model(None, None, true).unwrap();
    assert!(lines.iter().any(|l| l.contains("ZONEBUDGET")), "{lines:?}");
}
