//! Public surface: load every official MODFLOW 6 example, write it back, run MODFLOW 6 on the
//! original and on the copy, and require every output file to match byte for byte.
//!
//! Needs FLORS_MF6 (path to mf6). The examples folder is FLORS_EXAMPLES, or the MODFLOW 6.8.2
//! distribution's `examples` folder on this machine. An example whose original run fails or
//! takes too long compared nothing, so it fails the run unless FLORS_ALLOW_SKIP=1.
use flors::{load_simulation, Tok, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const DEFAULT_EXAMPLES: &str =
    r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64\examples";

/// Longest original run tested; FLORS_EXAMPLES_TIMEOUT (seconds) overrides the 1800 s
/// default, which the golden test also uses: the slowest examples take over 600 s of mf6.
fn time_limit() -> Duration {
    let s = std::env::var("FLORS_EXAMPLES_TIMEOUT").ok();
    Duration::from_secs(s.and_then(|s| s.parse().ok()).unwrap_or(1800))
}

/// How one example came out.
#[derive(Debug)]
enum Outcome {
    Identical { files: usize, secs_mf6: f64 },
    Differ(String),
    Skipped(String),
}

/// Simulation folders in the order `runall.bat` runs them, grouped by example: later
/// simulations of an example read the outputs of earlier ones.
fn run_order(root: &Path) -> Vec<(String, Vec<String>)> {
    let bat = std::fs::read_to_string(root.join("runall.bat")).expect("runall.bat");
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in bat.lines() {
        let Some(dir) = line.trim().strip_prefix("cd ") else {
            continue;
        };
        if dir.starts_with("..") {
            continue;
        }
        let dir = dir.trim().replace('\\', "/");
        let ex = dir.split('/').next().unwrap().to_string();
        match out.last_mut() {
            Some((e, sims)) if *e == ex => sims.push(dir),
            _ => out.push((ex, vec![dir])),
        }
    }
    out
}

fn copy_dir(src: &Path, dst: &Path) {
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

/// Run mf6 in `dir`, stopping it after `limit`. Ok(seconds) on normal termination.
fn run_mf6(mf6: &str, dir: &Path, log: &Path, limit: Duration) -> Result<f64, String> {
    let start = Instant::now();
    let mut child = Command::new(mf6)
        .current_dir(dir)
        .stdout(Stdio::from(std::fs::File::create(log).unwrap()))
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("took more than {} s", limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let text = std::fs::read_to_string(log).unwrap_or_default();
    if text.contains("Normal termination") {
        Ok(start.elapsed().as_secs_f64())
    } else {
        Err("did not terminate normally".into())
    }
}

fn files_under(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            files_under(&p, base, out);
        } else {
            out.push(p.strip_prefix(base).unwrap().to_path_buf());
        }
    }
}

/// Files MODFLOW 6 wrote in a simulation folder: everything not in the original input, except
/// listing files, which hold run dates and times.
fn outputs(input: &Path, run: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    files_under(run, run, &mut all);
    all.retain(|f| !input.join(f).exists());
    all.retain(|f| f.extension().is_none_or(|e| !e.eq_ignore_ascii_case("lst")));
    all.sort();
    all
}

fn check(src: &Path, work: &Path, mf6: &str, ex: &str, sims: &[String]) -> Outcome {
    let (a, b, c) = (work.join("A"), work.join("B"), work.join("C"));
    for d in [&a, &b, &c] {
        let _ = std::fs::remove_dir_all(d.join(ex));
    }
    copy_dir(&src.join(ex), &a.join(ex));
    let log = work.join(format!("{ex}.log"));
    let mut times = Vec::new();
    for s in sims {
        match run_mf6(mf6, &a.join(s), &log, time_limit()) {
            Ok(t) => times.push(t),
            Err(e) => return Outcome::Skipped(format!("original run of {s} {e}")),
        }
    }
    for (s, t) in sims.iter().zip(&times) {
        // The copy runs the same model: allow it three times the original's run, as a busy
        // machine slows runs unevenly.
        let limit = time_limit().max(Duration::from_secs_f64(3.0 * t));
        let mut sim = match load_simulation(src.join(s)) {
            Ok(sim) => sim,
            Err(e) => return Outcome::Differ(format!("load {s}: {e}")),
        };
        sim.ws = b.join(s);
        if let Err(e) = sim.write() {
            return Outcome::Differ(format!("write {s}: {e}"));
        }
        if let Err(e) = run_mf6(mf6, &sim.ws, &log, limit) {
            return Outcome::Differ(format!("flors copy of {s} {e}"));
        }
        if let Err(e) = round_trip(sim, &c.join(s)) {
            return Outcome::Differ(format!("round trip of {s}: {e}"));
        }
    }
    let mut n = 0;
    for s in sims {
        match compare_outputs(&src.join(s), &a.join(s), &b.join(s)) {
            Ok(k) => n += k,
            Err(e) => return Outcome::Differ(format!("{s}/{e}")),
        }
    }
    Outcome::Identical {
        files: n,
        secs_mf6: times.iter().sum(),
    }
}

/// Every output of run `a` must exist in run `b` with the same bytes; Ok(number compared).
fn compare_outputs(input: &Path, a: &Path, b: &Path) -> Result<usize, String> {
    let files = outputs(input, a);
    for f in &files {
        let x = std::fs::read(a.join(f)).unwrap();
        match std::fs::read(b.join(f)) {
            Ok(y) if x == y => {}
            Ok(y) => {
                let at = x.iter().zip(&y).position(|(p, q)| p != q);
                let at = at.unwrap_or(x.len().min(y.len()));
                return Err(format!("{}: differs from byte {at}", f.display()));
            }
            Err(_) => return Err(format!("{}: missing", f.display())),
        }
    }
    Ok(files.len())
}

/// Planted fault: a copy with one well pumping 10 percent more must fail the comparison, or
/// a pass above proves nothing.
#[test]
fn changed_input_is_detected() {
    let Ok(mf6) = std::env::var("FLORS_MF6") else {
        return;
    };
    let src = PathBuf::from(std::env::var("FLORS_EXAMPLES").unwrap_or(DEFAULT_EXAMPLES.into()));
    let ex = src.join("ex-gwf-twri01");
    if !ex.exists() {
        return;
    }
    let work = std::env::temp_dir().join("flors_examples_plant");
    let _ = std::fs::remove_dir_all(&work);
    copy_dir(&ex, &work.join("A"));
    let log = work.join("run.log");
    run_mf6(&mf6, &work.join("A"), &log, time_limit()).unwrap();
    let mut sim = load_simulation(&ex).unwrap();
    sim.ws = work.join("B");
    let wel = sim.models[0]
        .packages
        .iter_mut()
        .find(|p| p.spec.component == "gwf-wel")
        .unwrap();
    let mut rows = wel.get_rows_in(1, "stress_period_data").unwrap();
    let Some(Tok::Num(q)) = rows[0].last_mut() else {
        panic!("first well has no rate: {:?}", rows[0]);
    };
    *q *= 1.1;
    wel.set_in(1, "stress_period_data", Value::Rows(rows))
        .unwrap();
    sim.write().unwrap();
    run_mf6(&mf6, &sim.ws, &log, time_limit()).unwrap();
    // The heads file must exist and differ: a missing file would not show the check bites.
    match compare_outputs(&ex, &work.join("A"), &sim.ws) {
        Err(e) => assert!(e.contains("differs from byte"), "{e}"),
        Ok(_) => panic!("outputs still identical after changing a well rate"),
    }
}

/// Write the loaded simulation again, load that, and require the same simulation.
fn round_trip(mut sim: flors::Simulation, dir: &Path) -> Result<(), String> {
    sim.ws = dir.to_path_buf();
    sim.write().map_err(|e| e.to_string())?;
    let mut again = load_simulation(dir).map_err(|e| e.to_string())?;
    again.ws = sim.ws.clone();
    if again == sim {
        return Ok(());
    }
    let first = sim
        .packages()
        .into_iter()
        .zip(again.packages())
        .find(|(p, q)| p != q)
        .map(|(p, _)| p.fname.clone());
    Err(format!("loaded copy differs, first in {first:?}"))
}

#[test]
fn every_example_gives_identical_output() {
    let Ok(mf6) = std::env::var("FLORS_MF6") else {
        eprintln!("FLORS_MF6 not set; skipping the MODFLOW 6 examples");
        return;
    };
    let src = PathBuf::from(std::env::var("FLORS_EXAMPLES").unwrap_or(DEFAULT_EXAMPLES.into()));
    if !src.join("runall.bat").exists() {
        eprintln!("no examples at {}; skipping", src.display());
        return;
    }
    // FLORS_EXAMPLES_ONLY narrows the run to examples whose name contains it.
    let only = std::env::var("FLORS_EXAMPLES_ONLY").ok();
    let order = narrow(run_order(&src), only.as_deref()).unwrap_or_else(|e| panic!("{e}"));
    let work = std::env::temp_dir().join("flors_examples");
    std::fs::create_dir_all(&work).unwrap();
    let queue = Arc::new(Mutex::new(order.into_iter().collect::<VecDeque<_>>()));
    let results = Arc::new(Mutex::new(Vec::new()));
    // Half the logical cores, at most four as in the golden test: the machine is shared, and
    // a busier one slows the original runs past the time limit.
    let workers = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(1, 4));
    let handles: Vec<_> = (0..workers)
        .map(|_| {
            let (q, r) = (queue.clone(), results.clone());
            let (src, work, mf6) = (src.clone(), work.clone(), mf6.clone());
            std::thread::spawn(move || loop {
                let Some((ex, sims)) = q.lock().unwrap().pop_front() else {
                    break;
                };
                let o = check(&src, &work, &mf6, &ex, &sims);
                r.lock().unwrap().push((ex, o));
            })
        })
        .collect();
    handles.into_iter().for_each(|h| h.join().unwrap());
    let mut results = Arc::try_unwrap(results).unwrap().into_inner().unwrap();
    results.sort_by(|x, y| x.0.cmp(&y.0));
    let mut same = 0;
    let (mut files, mut secs) = (0, 0.0);
    let mut bad = Vec::new();
    for (ex, o) in &results {
        match o {
            Outcome::Identical { files: f, secs_mf6 } => {
                same += 1;
                files += f;
                secs += secs_mf6;
            }
            Outcome::Differ(why) => bad.push(format!("DIFFER  {ex}: {why}")),
            Outcome::Skipped(why) => bad.push(format!("SKIPPED {ex}: {why}")),
        }
    }
    eprintln!(
        "{same} of {} examples bit-identical ({files} output files, {secs:.1} s of original mf6 runs)",
        results.len()
    );
    bad.iter().for_each(|b| eprintln!("{b}"));
    let allow_skip = std::env::var("FLORS_ALLOW_SKIP").is_ok_and(|v| v == "1");
    let failed = failures(&bad, allow_skip);
    assert!(failed.is_empty(), "{} examples failed", failed.len());
}

/// Examples of `order` whose name contains `only` (all of them when None). Err when none is
/// left: a run that checks no example would pass.
fn narrow(
    order: Vec<(String, Vec<String>)>,
    only: Option<&str>,
) -> Result<Vec<(String, Vec<String>)>, String> {
    let left: Vec<_> = order
        .into_iter()
        .filter(|(e, _)| only.is_none_or(|o| e.contains(o)))
        .collect();
    match left.is_empty() {
        true => Err(format!("no example to check (filter {only:?})")),
        false => Ok(left),
    }
}

#[test]
fn a_filter_matching_no_example_fails() {
    let order = vec![(
        "ex-gwf-twri01".to_string(),
        vec!["ex-gwf-twri01".to_string()],
    )];
    assert_eq!(narrow(order.clone(), Some("twri")).map(|o| o.len()), Ok(1));
    assert!(narrow(order, Some("ex-gwf-twri01x")).is_err());
    assert!(narrow(Vec::new(), None).is_err());
}

/// The lines of `bad` that fail the run. A skipped example compared nothing, so it fails too
/// unless `allow_skip` (FLORS_ALLOW_SKIP=1) says skips are wanted.
fn failures(bad: &[String], allow_skip: bool) -> Vec<&String> {
    bad.iter()
        .filter(|b| !allow_skip || b.starts_with("DIFFER"))
        .collect()
}

#[test]
fn a_skipped_example_fails_unless_skips_are_allowed() {
    let bad = ["SKIPPED ex-a: original run of ex-a took more than 0 s".to_string()];
    assert_eq!(failures(&bad, false).len(), 1);
    assert!(failures(&bad, true).is_empty());
    let differ = ["DIFFER  ex-b: x.hds: differs from byte 8".to_string()];
    assert_eq!(failures(&differ, true).len(), 1);
}
