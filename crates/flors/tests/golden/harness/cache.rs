//! The golden cache shared with `scripts/golden_cache.py`: outputs of the untouched
//! examples, and FloPy's input and outputs, keyed by example and input hash.
//!
//! `<cache>/<example>/<key>/<name>/` holds the files and `<name>.json` its metadata, with
//! `"status": "ok"` and the list of files; a folder only gets its final name when complete.
use super::fnv;
use super::mf6::{self, Slots};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// FLORS_GOLDEN_CACHE, or %LOCALAPPDATA%\flors\golden-cache.
pub fn root() -> PathBuf {
    if let Ok(p) = std::env::var("FLORS_GOLDEN_CACHE") {
        return PathBuf::from(p);
    }
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("flors").join("golden-cache")
}

/// One complete cache folder.
pub struct Entry {
    /// Folder holding the files, paths relative to it as in `files`.
    pub dir: PathBuf,
    /// Relative paths, the example folder name first.
    pub files: Vec<String>,
    /// Seconds per simulation of the original run (empty for FloPy entries).
    pub secs: f64,
    /// Found in the cache rather than run now.
    pub cached: bool,
}

/// The complete folder `name` of `example` at input hash `key` under cache `root`.
pub fn lookup(root: &Path, example: &str, key: &str, name: &str) -> Option<Entry> {
    let base = root.join(example).join(key);
    let meta: Value =
        serde_json::from_str(&std::fs::read_to_string(base.join(format!("{name}.json"))).ok()?)
            .ok()?;
    if meta["status"] != "ok" || !base.join(name).is_dir() {
        return None;
    }
    let files = meta["files"].as_array()?;
    let secs = match &meta["mf6_s"] {
        Value::Object(m) => m.values().filter_map(Value::as_f64).sum(),
        v => v.as_f64().unwrap_or(0.0),
    };
    Some(Entry {
        dir: base.join(name),
        files: files
            .iter()
            .filter_map(|f| f.as_str().map(String::from))
            .collect(),
        secs,
        cached: true,
    })
}

/// What [`original`] needs to find or make one original run.
pub struct Job<'a> {
    /// mf6 executable.
    pub mf6: &'a str,
    /// Cache root.
    pub root: &'a Path,
    /// Folder holding the examples.
    pub examples: &'a Path,
    /// Example folder name.
    pub example: &'a str,
    /// Simulation folders in run order.
    pub sims: &'a [String],
    /// Input hash.
    pub key: &'a str,
}

/// Outputs of the untouched example: from the cache, or run now in `work` and cached.
pub fn original(j: &Job, work: &Path, slots: &Slots) -> Result<Entry, String> {
    let (mf6, root, examples, example, sims, key) =
        (j.mf6, j.root, j.examples, j.example, j.sims, j.key);
    if let Some(e) = lookup(root, example, key, "original") {
        return Ok(e);
    }
    let run = work.join("original");
    let _ = std::fs::remove_dir_all(&run);
    mf6::copy_dir(&examples.join(example), &run.join(example)).map_err(|e| e.to_string())?;
    let inputs: HashSet<String> = fnv::tree_files(&run).into_iter().collect();
    let secs = mf6::run_chain(mf6, &run, sims, slots)?;
    let files = mf6::outputs(&run, &inputs);
    store(
        &root.join(example).join(key),
        &run,
        &files,
        secs,
        "original",
    )?;
    let _ = std::fs::remove_dir_all(&run);
    let mut e = lookup(root, example, key, "original").ok_or("cache entry vanished")?;
    e.cached = false;
    Ok(e)
}

/// Move `files` from `src` into `dst/name`, then write `dst/name.json`. When another
/// process stored the same entry first, its copy is kept.
fn store(dst: &Path, src: &Path, files: &[String], secs: f64, name: &str) -> Result<(), String> {
    let tmp = dst.join(format!("{name}.tmp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    for f in files {
        let to = tmp.join(f);
        std::fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        if std::fs::rename(src.join(f), &to).is_err() {
            std::fs::copy(src.join(f), &to).map_err(|e| e.to_string())?;
        }
    }
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    if std::fs::rename(&tmp, dst.join(name)).is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
        return Ok(());
    }
    let meta = json!({"status": "ok", "mf6_s": secs, "files": files});
    std::fs::write(dst.join(format!("{name}.json")), meta.to_string()).map_err(|e| e.to_string())
}
