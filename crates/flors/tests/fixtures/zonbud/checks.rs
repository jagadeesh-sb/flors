//! Shared helpers for tests/zonebudget.rs: fixtures, zbud6, example runs and comparisons
//! with what FloPy 3.12.0 wrote and read (scripts/fixtures_zonbud.py).
#![allow(dead_code)]
use flors::zonebudget::{Zone, ZoneBudgetTable};
use serde_json::Value as J;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

/// A fixture written by `scripts/fixtures_zonbud.py`.
pub fn fixture(case: &str) -> J {
    let text = std::fs::read_to_string(format!("{FIX}/zonbud/{case}.json")).expect("fixture");
    serde_json::from_str(&text).expect("fixture JSON")
}

/// zbud6: FLORS_ZBUD6, else beside FLORS_MF6. None only when skips are allowed.
pub fn zbud6() -> Option<PathBuf> {
    let p = std::env::var("FLORS_ZBUD6")
        .map(PathBuf::from)
        .ok()
        .or_else(|| {
            let mf6 = PathBuf::from(std::env::var("FLORS_MF6").ok()?);
            Some(mf6.with_file_name(format!("zbud6{}", std::env::consts::EXE_SUFFIX)))
        });
    if let Some(p) = p.filter(|p| p.is_file()) {
        return Some(p);
    }
    let why = "no zbud6: set FLORS_ZBUD6, or FLORS_MF6 with zbud6 beside it";
    assert!(
        crate::need::allow_skip(),
        "{why}, or FLORS_ALLOW_SKIP=1 to skip this test on purpose"
    );
    eprintln!("SKIPPED: {why}");
    None
}

/// A fresh scratch folder under the system temp folder.
pub fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("flors_zonbud").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Copy the case's example and patch files to a scratch folder and run mf6 there.
pub fn run_example(fx: &J, examples: &Path, mf6: &str, name: &str) -> PathBuf {
    let ws = scratch(name);
    let src = examples.join(fx["example"].as_str().unwrap());
    for e in std::fs::read_dir(&src).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            std::fs::copy(&p, ws.join(p.file_name().unwrap())).unwrap();
        }
    }
    for p in fx["patches"].as_array().unwrap() {
        let p = p.as_str().unwrap();
        std::fs::copy(format!("{FIX}/readers/{p}"), ws.join(p)).unwrap();
    }
    let out = Command::new(mf6).current_dir(&ws).output().unwrap();
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("Normal termination"),
        "mf6 failed in {}",
        ws.display()
    );
    ws
}

/// The zones of a fixture pattern, as the formulas in scripts/fixtures_zonbud.py.
pub fn zones(pattern: &str, n: usize) -> Vec<i64> {
    (0..n as i64)
        .map(|i| match pattern {
            "mod3" => i % 3 + 1,
            "with0" => (7 * i) % 4,
            other => panic!("unknown pattern {other}"),
        })
        .collect()
}

/// Word-wise FNV-1a, as `fnv` in scripts/fixtures_zonbud.py.
pub fn fnv(words: impl IntoIterator<Item = u64>) -> String {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for w in words {
        h = (h ^ w).wrapping_mul(0x0100_0000_01B3);
    }
    format!("{h:016x}")
}

fn bits(x: f64) -> u64 {
    if x.is_nan() {
        0x7FF8_0000_0000_0000
    } else {
        x.to_bits()
    }
}

/// Bytes against a fixture `{"n", "hash"}`.
pub fn same_bytes(what: &str, got: &[u8], want: &J) -> Result<(), String> {
    let h = fnv(got.iter().map(|&b| u64::from(b)));
    match (
        got.len() as u64 == want["n"].as_u64().unwrap(),
        h == want["hash"],
    ) {
        (true, true) => Ok(()),
        _ => Err(format!("{what}: {} bytes differ from FloPy's", got.len())),
    }
}

/// Numbers against a fixture `{"n", "hash"}`, bit for bit.
pub fn same_floats(what: &str, got: &[f64], want: &J) -> Result<(), String> {
    let h = fnv(got.iter().map(|&x| bits(x)));
    match (
        got.len() as u64 == want["n"].as_u64().unwrap(),
        h == want["hash"],
    ) {
        (true, true) => Ok(()),
        _ => Err(format!("{what}: {} values differ from FloPy's", got.len())),
    }
}

/// Text FloPy wrote against flors' text, line endings aside: FloPy writes in Python's
/// text mode, CRLF on Windows.
pub fn same_text(what: &str, got: &str, want: &J) -> Result<(), String> {
    let want = want.as_str().unwrap().replace("\r\n", "\n");
    let first = got.lines().zip(want.lines()).position(|(a, b)| a != b);
    match (got == want, first) {
        (true, _) => Ok(()),
        (false, Some(i)) => Err(format!("{what}: line {} differs from FloPy's", i + 1)),
        (false, None) => Err(format!("{what}: length differs from FloPy's")),
    }
}

/// A table against FloPy's `get_budget` record array. With `values` false only the
/// fields, names and steps are compared, not the zone values.
pub fn same_table(t: &ZoneBudgetTable, want: &J, values: bool) -> Result<(), String> {
    let mut fields: Vec<String> = ["totim", "time_step", "stress_period", "name"]
        .into_iter()
        .filter(|f| t.has_totim || *f != "totim")
        .map(String::from)
        .collect();
    fields.extend(t.zone_names.iter().cloned());
    let wf: Vec<&str> = want["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    if fields != wf {
        return Err(format!("fields {fields:?}, FloPy {wf:?}"));
    }
    let names: Vec<&str> = t.records.iter().map(|r| r.name.as_str()).collect();
    same_bytes("names", names.join("\n").as_bytes(), &want["names"])?;
    let col = |f: fn(&flors::zonebudget::ZbRecord) -> f64| -> Vec<f64> {
        t.records.iter().map(f).collect()
    };
    same_floats("totim", &col(|r| r.totim), &want["totim"])?;
    same_floats(
        "time_step",
        &col(|r| r.time_step as f64),
        &want["time_step"],
    )?;
    same_floats(
        "stress_period",
        &col(|r| r.stress_period as f64),
        &want["stress_period"],
    )?;
    if values {
        for z in &t.zone_names {
            same_floats(z, &t.zone(z).unwrap(), &want["zones"][z])?;
        }
    }
    Ok(())
}

/// The get_budget arguments of a fixture selection.
pub struct Args {
    pub names: Option<Vec<String>>,
    pub zones: Option<Vec<Zone>>,
    pub net: bool,
}

pub fn args(a: &J) -> Args {
    let strings = |v: &J| {
        v.as_array()
            .map(|x| x.iter().map(|s| s.as_str().unwrap().to_string()).collect())
    };
    let zone = |z: &J| match z.as_i64() {
        Some(k) => Zone::Num(k),
        None => Zone::Name(z.as_str().unwrap().to_string()),
    };
    Args {
        names: strings(&a["names"]),
        zones: a["zones"].as_array().map(|z| z.iter().map(zone).collect()),
        net: a["net"].as_bool().unwrap_or(false),
    }
}

/// zbud6's output files of two runs, compared byte for byte.
pub fn same_outputs(a: &Path, b: &Path, files: &[&str]) -> Result<(), String> {
    for f in files {
        let (x, y) = (std::fs::read(a.join(f)), std::fs::read(b.join(f)));
        match (x, y) {
            (Ok(x), Ok(y)) if x == y => {}
            (Ok(_), Ok(_)) => return Err(format!("{f} differs")),
            _ => return Err(format!("{f} is missing")),
        }
    }
    Ok(())
}
