//! What each example gave, the per-example lines and totals, and flors' timings for the
//! speed charts.
use super::diff::Worst;
use super::parity::Parity;
use super::series::Series;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// flors seconds for one example, summed over its simulations: load_simulation,
/// Simulation::write, MODFLOW 6 on the copy, and reading plus hashing every output (the
/// work golden.py's read time covers).
#[derive(Debug, Clone, Default)]
pub struct Times {
    pub load: f64,
    pub write: f64,
    pub mf6: f64,
    pub read: f64,
}

/// One output file of flors' run: reader kind, byte hash, and its series.
#[derive(Debug, Clone)]
pub struct Output {
    pub kind: String,
    pub bytes_fnv: String,
    pub series: Vec<Series>,
}

/// Against one other run: output files it wrote, how many flors matched byte for byte,
/// its series and how many flors matched in every bit, and the largest value difference.
#[derive(Debug, Default)]
pub struct Tally {
    pub files: usize,
    pub same: usize,
    pub series: usize,
    pub series_same: usize,
    pub worst: Worst,
}

/// The result of one example. `problems` fail the test; `notes` are reported only.
#[derive(Debug, Default)]
pub struct Outcome {
    pub example: String,
    pub problems: Vec<String>,
    pub notes: Vec<String>,
    /// FloPy's outcome in the reference; empty without one.
    pub flopy_status: String,
    pub times: Option<Times>,
    /// flors' outputs by relative path.
    pub outputs: BTreeMap<String, Output>,
    pub original: Tally,
    pub flopy: Tally,
    /// "cached FloPy run" or "reference only": where the FloPy differences came from.
    pub flopy_mode: String,
    /// The reference records FloPy's run equal to the original in every output byte.
    pub flopy_is_original: bool,
    /// Series hashes of FloPy's readings checked against flors' readings of the same file.
    pub reader_checks: usize,
    /// Input value parity, when FloPy's input is in the cache.
    pub parity: Option<Parity>,
}

impl Outcome {
    /// A fresh outcome for `example`.
    pub fn new(example: &str) -> Self {
        Outcome {
            example: example.into(),
            ..Default::default()
        }
    }

    /// Every output of the original run came out with the same bytes, and nothing else.
    pub fn equals_original(&self) -> bool {
        let t = &self.original;
        t.files > 0 && t.same == t.files && self.outputs.len() == t.files
    }

    /// Every output of FloPy's run came out with the same bytes, and nothing else.
    pub fn equals_flopy(&self) -> bool {
        let t = &self.flopy;
        self.flopy_status == "ok"
            && t.files > 0
            && t.same == t.files
            && self.outputs.len() == t.files
    }
}

fn worst(w: &Worst) -> String {
    if let Some(s) = &w.structure {
        return format!("layout differs ({s})");
    }
    if w.n_diff == 0 {
        return "0".into();
    }
    format!(
        "abs {:.3e} rel {:.3e} ({} values, at {})",
        w.abs, w.rel, w.n_diff, w.at
    )
}

/// One line per example.
pub fn line(o: &Outcome) -> String {
    let (a, b) = (&o.original, &o.flopy);
    let mut s = format!(
        "{:<28} original {}/{} files same, max diff {} | FloPy {}",
        o.example,
        a.same,
        a.files,
        worst(&a.worst),
        o.flopy_status
    );
    if o.flopy_status == "ok" {
        s += &format!(
            ": {}/{} files, {}/{} series same, max diff {} [{}]",
            b.same,
            b.files,
            b.series_same,
            b.series,
            worst(&b.worst),
            o.flopy_mode
        );
    }
    if let Some(p) = &o.parity {
        s += &format!(
            " | input {} exact, {} rounded, {} differ, {} unpaired",
            p.exact, p.rounded, p.mismatched, p.unpaired
        );
    }
    s
}

/// The totals, as lines.
pub fn totals(all: &[Outcome]) -> Vec<String> {
    let n = all.len();
    let flopy_ok = all.iter().filter(|o| o.flopy_status == "ok").count();
    let (mut ow, mut fw, mut p) = (Worst::default(), Worst::default(), Parity::default());
    for o in all {
        ow.merge(&o.original.worst);
        fw.merge(&o.flopy.worst);
        if let Some(q) = &o.parity {
            p.merge(q);
        }
    }
    let sum = |f: fn(&Outcome) -> usize| all.iter().map(f).sum::<usize>();
    let count = |f: fn(&Outcome) -> bool| all.iter().filter(|o| f(o)).count();
    let cached = count(|o| o.flopy_mode == "cached FloPy run");
    vec![
        format!("examples checked: {n}"),
        format!(
            "flors equals the original run bit for bit: {} of {n} examples ({} of {} files)",
            count(Outcome::equals_original),
            sum(|o| o.original.same),
            sum(|o| o.original.files)
        ),
        format!("largest difference from the original: {}", worst(&ow)),
        format!("FloPy loads, writes and runs {flopy_ok} of {n} examples (reference status ok)"),
        format!(
            "FloPy's run equals the original in every output byte (per the references): {} of {flopy_ok}",
            count(|o| o.flopy_is_original)
        ),
        format!(
            "flors equals FloPy bit for bit: {} of {flopy_ok} examples ({} of {} files, {} of {} series)",
            count(Outcome::equals_flopy),
            sum(|o| o.flopy.same),
            sum(|o| o.flopy.files),
            sum(|o| o.flopy.series_same),
            sum(|o| o.flopy.series)
        ),
        format!("largest difference from FloPy: {}", worst(&fw)),
        format!(
            "FloPy differences from the cached FloPy run in {cached} examples, from the reference in {}",
            flopy_ok.saturating_sub(cached)
        ),
        format!("series hashes checked against FloPy's readings: {}", sum(|o| o.reader_checks)),
        format!(
            "input parity in {} examples: {} numbers exact, {} equal after FloPy's 8-decimal rounding, {} differ; {} words differ; {} items unpaired",
            count(|o| o.parity.is_some()),
            p.exact,
            p.rounded,
            p.mismatched,
            p.words_differ,
            p.unpaired
        ),
    ]
}

/// Write flors' timings to `path` in the layout of bench/results/flopy_times.json.
pub fn write_times(path: &Path, all: &[Outcome], date: &str, jobs: usize) -> std::io::Result<()> {
    let mut ex = Map::new();
    for o in all {
        if let Some(t) = &o.times {
            ex.insert(
                o.example.clone(),
                json!({"load_s": t.load, "write_s": t.write, "mf6_s": t.mf6, "read_s": t.read}),
            );
        }
    }
    let doc = json!({
        "date": date,
        "flors": env!("CARGO_PKG_VERSION"),
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "jobs": jobs,
        "examples": Value::Object(ex),
    });
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&doc).unwrap())
}
