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

/// Largest gap allowed off Windows between a rotated grid's coordinates and FloPy's, in
/// units in the last place of the grid's largest coordinate. The fixtures were made on
/// Windows, and sin and cos round differently in other C libraries. A coordinate near zero
/// is a difference of terms as large as the grid, so its error is measured on that scale.
const ULPS_OFF_WINDOWS: u64 = 4;

/// Coordinates that went through sin and cos: bit for bit on Windows, where the fixtures
/// were made, and within `ULPS_OFF_WINDOWS` of the stored values elsewhere.
pub fn same_coords(what: &str, got: &[f64], want: &J) -> Result<(), String> {
    let exact = same_hash(what, got, want);
    if exact.is_ok() || cfg!(windows) {
        return exact;
    }
    within_ulps(what, got, want, ULPS_OFF_WINDOWS)
}

/// `got` against the stored `values` of `want`, each within `ulps` units in the last place
/// of the largest stored value.
pub fn within_ulps(what: &str, got: &[f64], want: &J, ulps: u64) -> Result<(), String> {
    let Some(values) = want["values"].as_array() else {
        return Err(format!(
            "{what}: values differ from FloPy (no stored values)"
        ));
    };
    let want: Vec<f64> = values.iter().map(|x| x.as_f64().unwrap()).collect();
    if got.len() != want.len() {
        return Err(format!(
            "{what}: {} values, FloPy {}",
            got.len(),
            want.len()
        ));
    }
    let scale = want.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let tol = ulps as f64 * (f64::from_bits(scale.to_bits() + 1) - scale);
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        if (g - w).abs() > tol {
            return Err(format!("{what}[{i}]: {g} vs FloPy {w}"));
        }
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

/// Planted shifts of the largest value: 4 units in its last place pass the off-Windows
/// check, 5 do not; so does a gap of 5 such units on a value near zero.
#[test]
fn coordinate_tolerance_is_four_ulps() {
    let want = serde_json::json!({"n": 2, "hash": "0", "values": [1234.5, -250.25]});
    let shift = |n: u64| -> Vec<f64> {
        [1234.5f64, -250.25]
            .map(|x| f64::from_bits(x.to_bits() + n))
            .to_vec()
    };
    assert_eq!(within_ulps("x", &shift(0), &want, 4), Ok(()));
    assert_eq!(within_ulps("x", &shift(4), &want, 4), Ok(()));
    assert!(within_ulps("x", &shift(5), &want, 4).is_err());
    assert!(within_ulps("x", &[1234.5], &want, 4).is_err());
    let unit = f64::from_bits(1234.5f64.to_bits() + 1) - 1234.5;
    let near_zero = serde_json::json!({"n": 2, "hash": "0", "values": [1234.5, -0.75]});
    assert_eq!(
        within_ulps("x", &[1234.5, -0.75 + 4.0 * unit], &near_zero, 4),
        Ok(())
    );
    assert!(within_ulps("x", &[1234.5, -0.75 + 5.0 * unit], &near_zero, 4).is_err());
}
