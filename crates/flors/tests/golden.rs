//! Public surface: flors against FloPy 3.12.0 and against MODFLOW 6's own input, on every
//! official MODFLOW 6 example.
//!
//! `python scripts/golden.py` saves FloPy's results in tests/golden/<example>.json and keeps
//! the runs in the golden cache (FLORS_GOLDEN_CACHE, default %LOCALAPPDATA%\flors\golden-cache).
//! For each example this test loads the input with flors, writes it, runs MODFLOW 6 (the
//! untouched input runs alongside when it is not cached), reads every output with the flors
//! readers and compares: bytes and values with the original run, hashes and values with
//! FloPy's run, and the numbers flors loads from FloPy's written input with the original's.
//! Input parity fails when FloPy's input is not cached, unless FLORS_ALLOW_SKIP=1.
//!
//! Needs FLORS_MF6 and the examples (fixtures/need.rs); without them the tests fail unless
//! FLORS_ALLOW_SKIP=1. FLORS_GOLDEN_ONLY narrows the run to examples whose name contains it;
//! FLORS_BENCH_OUT names a JSON file for flors' timings (relative to the repository root).
#[path = "golden/harness/cache.rs"]
mod cache;
#[path = "golden/harness/check.rs"]
mod check;
#[path = "golden/harness/diff.rs"]
mod diff;
#[path = "golden/harness/fnv.rs"]
mod fnv;
#[path = "golden/harness/mf6.rs"]
mod mf6;
#[path = "fixtures/need.rs"]
mod need;
#[path = "golden/harness/parity.rs"]
mod parity;
#[path = "golden/harness/plants.rs"]
mod plants;
#[path = "golden/harness/refs.rs"]
mod refs;
#[path = "golden/harness/report.rs"]
mod report;
#[path = "golden/harness/run.rs"]
mod run;
#[path = "golden/harness/series.rs"]
mod series;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// MODFLOW 6 processes at a time: the machine is shared with other long jobs.
const JOBS: usize = 4;

/// Everything a run on `examples` needs; None only when MODFLOW 6 is missing and skips
/// are allowed (fixtures/need.rs).
fn context(examples: PathBuf) -> Option<run::Ctx> {
    Some(run::Ctx {
        mf6: need::mf6()?,
        examples,
        cache: cache::root(),
        slots: mf6::Slots::new(JOBS),
        allow_skip: need::allow_skip(),
    })
}

/// Today's date (UTC) as YYYY-MM-DD, for the timings file.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = (secs / 86_400) as i64 + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Run `order` on JOBS worker threads and return the outcomes sorted by example.
fn run_all(ctx: Arc<run::Ctx>, order: Vec<(String, Vec<String>)>) -> Vec<report::Outcome> {
    let queue = Arc::new(Mutex::new(order.into_iter().collect::<VecDeque<_>>()));
    let done = Arc::new(Mutex::new(Vec::new()));
    let handles: Vec<_> = (0..JOBS)
        .map(|_| {
            let (q, d, ctx) = (queue.clone(), done.clone(), ctx.clone());
            std::thread::spawn(move || loop {
                let Some((ex, sims)) = q.lock().unwrap().pop_front() else {
                    break;
                };
                let r = refs::load(&refs::dir(), &ex);
                let o = run::check_example(&ctx, &ex, &sims, r);
                eprintln!("{}", report::line(&o));
                d.lock().unwrap().push(o);
            })
        })
        .collect();
    handles.into_iter().for_each(|h| h.join().unwrap());
    let mut all = Arc::try_unwrap(done).unwrap().into_inner().unwrap();
    all.sort_by(|a, b| a.example.cmp(&b.example));
    all
}

#[test]
fn every_example_against_flopy_and_the_original() {
    let Some(examples) = need::examples() else {
        return;
    };
    let order = mf6::run_order(&examples);
    let names: Vec<String> = order.iter().map(|(e, _)| e.clone()).collect();
    let coverage = refs::coverage(&names, &refs::names(&refs::dir()));
    // Missing references fail even where MODFLOW 6 is not available to run the rest.
    let Some(ctx) = context(examples) else {
        assert!(
            names.is_empty() || coverage.is_ok(),
            "{}",
            coverage.unwrap_err()
        );
        return;
    };
    let only = std::env::var("FLORS_GOLDEN_ONLY").ok();
    let order = mf6::narrow(order, only.as_deref()).unwrap_or_else(|e| panic!("{e}"));
    let all = run_all(Arc::new(ctx), order);
    for o in &all {
        o.notes
            .iter()
            .for_each(|n| eprintln!("NOTE    {}: {n}", o.example));
        o.problems
            .iter()
            .for_each(|p| eprintln!("PROBLEM {}: {p}", o.example));
    }
    report::totals(&all).iter().for_each(|l| eprintln!("{l}"));
    if let Ok(p) = std::env::var("FLORS_BENCH_OUT") {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let path = root.join(p);
        report::write_times(&path, &all, &today(), JOBS).unwrap();
        eprintln!("flors timings written to {}", path.display());
    }
    let failed: Vec<_> = all
        .iter()
        .filter(|o| !o.problems.is_empty())
        .map(|o| &o.example)
        .collect();
    assert!(
        failed.is_empty(),
        "{} examples have problems: {failed:?}",
        failed.len()
    );
    assert!(
        only.is_some() || coverage.is_ok(),
        "{}",
        coverage.unwrap_err()
    );
}

#[test]
fn fnv_matches_known_values() {
    assert_eq!(fnv::hex(fnv::bytes(fnv::BASIS, b"")), "cbf29ce484222325");
    assert_eq!(
        fnv::hex(fnv::bytes(fnv::BASIS, b"hello")),
        "a430d84680aabd0b"
    );
    // NaN payloads hash alike; -0.0 and 0.0 do not.
    assert_eq!(fnv::float_word(f64::NAN), fnv::float_word(-f64::NAN));
    assert_ne!(fnv::float_word(0.0), fnv::float_word(-0.0));
}

#[test]
fn a_filter_matching_no_example_fails() {
    let order = vec![(
        "ex-gwf-twri01".to_string(),
        vec!["ex-gwf-twri01".to_string()],
    )];
    assert_eq!(
        mf6::narrow(order.clone(), Some("twri")).map(|o| o.len()),
        Ok(1)
    );
    assert!(mf6::narrow(order, Some("ex-gwf-twri01x")).is_err());
    assert!(mf6::narrow(Vec::new(), None).is_err());
}

#[test]
fn a_missing_example_or_reference_fails() {
    plants::missing_example_or_reference();
}

#[test]
fn a_changed_reference_hash_fails() {
    let Some(ctx) = need::examples().and_then(context) else {
        return;
    };
    plants::changed_reference_hash(&ctx);
}

#[test]
fn input_parity_catches_a_changed_number() {
    if let Some(ex) = need::examples() {
        plants::changed_input_number(&ex);
    }
}

#[test]
fn input_parity_catches_lost_rows_packages_and_words() {
    if let Some(ex) = need::examples() {
        plants::lost_input_fails_parity(&ex);
    }
}

/// Without MODFLOW 6 or the examples these tests fail, unless the skip is wanted.
#[test]
fn a_test_without_mf6_or_examples_fails_unless_skips_are_allowed() {
    need::fail_unless_skips_allowed(&[
        "a_changed_reference_hash_fails",
        "input_parity_catches_a_changed_number",
    ]);
}
