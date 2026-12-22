//! The committed references written by `scripts/golden.py`, one JSON file per example.
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// FloPy's difference from the original run for one series, as golden.py measured it.
#[derive(Debug, Clone, PartialEq)]
pub struct RefDiff {
    /// Largest absolute difference.
    pub abs: f64,
    /// Largest relative difference.
    pub rel: f64,
    /// Values whose bits differ.
    pub n_diff: u64,
    /// Values NaN on one side only.
    pub nan_mismatch: u64,
    /// Set when the records do not line up.
    pub structure: Option<String>,
}

impl RefDiff {
    /// True when FloPy's series equals the original in every bit.
    pub fn is_zero(&self) -> bool {
        self.structure.is_none() && self.n_diff == 0 && self.nan_mismatch == 0
    }
}

/// One series of one file of FloPy's run.
#[derive(Debug, Clone)]
pub struct RefSeries {
    /// Series name.
    pub name: String,
    /// Word hash of FloPy's values.
    pub hash: String,
    /// Word hash of the original run's values, read by FloPy.
    pub original_hash: Option<String>,
    /// FloPy's difference from the original.
    pub diff: Option<RefDiff>,
}

/// One output file of FloPy's run.
#[derive(Debug, Clone)]
pub struct RefFile {
    /// Reader kind: head, budget, grb, obs, csv or raw.
    pub kind: String,
    /// Byte hash of FloPy's file.
    pub bytes_fnv: String,
    /// Byte hash of the original run's file.
    pub original_bytes_fnv: Option<String>,
    /// Series in file order.
    pub series: Vec<RefSeries>,
}

/// The reference of one example.
#[derive(Debug, Clone)]
pub struct Reference {
    /// Example folder name.
    pub example: String,
    /// Cache key of the input it was made from.
    pub input_key: String,
    /// FloPy's outcome: ok, load_failed, write_failed or run_failed.
    pub flopy_status: String,
    /// FloPy's error when it failed.
    pub flopy_error: String,
    /// Output files of FloPy's run.
    pub files: BTreeMap<String, RefFile>,
    /// Output files the original run wrote and FloPy's did not.
    pub only_in_original: Vec<String>,
}

fn num(v: &Value) -> f64 {
    match v.as_str() {
        Some("inf") => f64::INFINITY,
        Some("-inf") => f64::NEG_INFINITY,
        Some(_) => f64::NAN,
        None => v.as_f64().unwrap_or(f64::NAN),
    }
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn series(v: &Value) -> RefSeries {
    let diff = v.get("diff").map(|d| RefDiff {
        abs: d.get("max_abs").map_or(0.0, num),
        rel: d.get("max_rel").map_or(0.0, num),
        n_diff: d["n_diff"].as_u64().unwrap_or(0),
        nan_mismatch: d["nan_mismatch"].as_u64().unwrap_or(0),
        structure: d.get("structure").map(s),
    });
    RefSeries {
        name: s(&v["name"]),
        hash: s(&v["hash"]),
        original_hash: v.get("original_hash").map(s),
        diff,
    }
}

/// Parse a reference document.
pub fn parse(text: &str) -> Result<Reference, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    for (k, f) in v["files"].as_object().ok_or("no files object")? {
        let series = f["series"]
            .as_array()
            .map_or(Vec::new(), |a| a.iter().map(series).collect());
        let file = RefFile {
            kind: s(&f["kind"]),
            bytes_fnv: s(&f["bytes_fnv"]),
            original_bytes_fnv: f.get("original_bytes_fnv").map(s),
            series,
        };
        files.insert(k.clone(), file);
    }
    let only = v["only_in_original"]
        .as_array()
        .map_or(Vec::new(), |a| a.iter().map(s).collect());
    Ok(Reference {
        example: s(&v["example"]),
        input_key: s(&v["input_key"]),
        flopy_status: s(&v["flopy"]["status"]),
        flopy_error: s(&v["flopy"]["error"]),
        files,
        only_in_original: only,
    })
}

/// The committed reference folder.
pub fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
}

/// The reference of `example` in `dir`; Err says why there is none.
pub fn load(dir: &Path, example: &str) -> Result<Reference, String> {
    let p = dir.join(format!("{example}.json"));
    let text = std::fs::read_to_string(&p)
        .map_err(|_| format!("no reference {}: run python scripts/golden.py", p.display()))?;
    parse(&text).map_err(|e| format!("reference {} does not parse: {e}", p.display()))
}

/// Example names that have a reference in `dir`.
pub fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter_map(|n| n.strip_suffix(".json").map(String::from))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Every example must have a reference and every reference an example.
pub fn coverage(examples: &[String], refs: &[String]) -> Result<(), String> {
    let missing: Vec<_> = examples.iter().filter(|e| !refs.contains(e)).collect();
    let orphan: Vec<_> = refs.iter().filter(|r| !examples.contains(r)).collect();
    if missing.is_empty() && orphan.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} examples have no reference {missing:?}; {} references have no example {orphan:?}",
        missing.len(),
        orphan.len()
    ))
}
