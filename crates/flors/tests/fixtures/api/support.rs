//! Shared helpers for the API tests: fixtures, the examples folder and array hashes.
#![allow(dead_code)]
use serde_json::Value as J;
use std::path::{Path, PathBuf};

const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/api");

/// A fixture written by `scripts/fixtures_api.py`.
pub fn fixture(name: &str) -> J {
    let text = std::fs::read_to_string(format!("{FIX}/{name}.json")).expect("fixture");
    serde_json::from_str(&text).expect("fixture JSON")
}

pub use crate::need::{examples, mf6};

/// A fresh scratch folder under the system temp folder.
pub fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("flors_api").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn word(x: f64) -> u64 {
    if x.is_nan() {
        0x7FF8_0000_0000_0000
    } else {
        x.to_bits()
    }
}

/// Word-wise FNV-1a over the IEEE 754 bits, as `fnv` in scripts/fixtures_api.py.
pub fn hash(v: &[f64]) -> String {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for x in v {
        h = (h ^ word(*x)).wrapping_mul(0x0100_0000_01B3);
    }
    format!("{h:016x}")
}

/// Compare an array with a fixture `{"n", "hash"}`; `Err` names the first mismatch.
pub fn same_hash(what: &str, got: &[f64], want: &J) -> Result<(), String> {
    let n = want["n"]
        .as_u64()
        .ok_or_else(|| format!("{what}: no fixture"))? as usize;
    if got.len() != n {
        return Err(format!("{what}: {} values, FloPy {n}", got.len()));
    }
    if hash(got) != want["hash"].as_str().unwrap() {
        return Err(format!("{what}: values differ from FloPy"));
    }
    Ok(())
}

/// Run mf6 in `dir`; true on normal termination.
pub fn run(mf6: &str, dir: &Path) -> bool {
    let out = std::process::Command::new(mf6)
        .current_dir(dir)
        .output()
        .expect("mf6 runs");
    String::from_utf8_lossy(&out.stdout).contains("Normal termination")
}

/// Each package's FloPy-style name and file name, in package order.
pub fn names_of(m: &flors::sim::Model) -> Vec<[String; 2]> {
    m.packages
        .iter()
        .zip(m.package_names())
        .map(|(p, n)| [n, p.fname.clone()])
        .collect()
}

/// `[name, file]` pairs from a fixture list of two-string rows.
pub fn json_pairs(j: &J) -> Vec<[String; 2]> {
    let rows = j.as_array().unwrap();
    let s = |r: &J, i: usize| r[i].as_str().unwrap().to_string();
    rows.iter().map(|r| [s(r, 0), s(r, 1)]).collect()
}

/// Copy a folder tree.
pub fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let to = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), to).unwrap();
        }
    }
}

/// The bytes of `file` in two run folders are the same.
pub fn same_file(a: &Path, b: &Path, file: &str) -> bool {
    let x = std::fs::read(a.join(file)).unwrap_or_else(|e| panic!("{file} in {a:?}: {e}"));
    let y = std::fs::read(b.join(file)).unwrap_or_else(|e| panic!("{file} in {b:?}: {e}"));
    x == y
}

/// Numbers of a JSON array.
pub fn floats(j: &J) -> Vec<f64> {
    j.as_array()
        .map(|a| a.iter().map(|x| x.as_f64().unwrap()).collect())
        .unwrap_or_default()
}
