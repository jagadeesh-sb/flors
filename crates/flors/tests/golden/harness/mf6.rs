//! Run MODFLOW 6 with a shared cap on how many run at once, and list what a run wrote.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// A counting semaphore: the machine is shared, so at most N mf6 processes run at a time.
pub struct Slots {
    free: Mutex<usize>,
    cv: Condvar,
}

impl Slots {
    /// `n` slots.
    pub fn new(n: usize) -> Self {
        Slots {
            free: Mutex::new(n),
            cv: Condvar::new(),
        }
    }

    fn take(&self) {
        let mut f = self.free.lock().unwrap();
        while *f == 0 {
            f = self.cv.wait(f).unwrap();
        }
        *f -= 1;
    }

    fn give(&self) {
        *self.free.lock().unwrap() += 1;
        self.cv.notify_one();
    }
}

/// Longest single mf6 run: FLORS_GOLDEN_TIMEOUT seconds, 1800 by default (as golden.py).
pub fn time_limit() -> Duration {
    let s = std::env::var("FLORS_GOLDEN_TIMEOUT").ok();
    Duration::from_secs_f64(s.and_then(|s| s.parse().ok()).unwrap_or(1800.0))
}

/// Run mf6 in `dir` inside one slot. Ok(seconds) on normal termination.
pub fn run(mf6: &str, dir: &Path, slots: &Slots) -> Result<f64, String> {
    let log = dir.join("mf6.stdout");
    slots.take();
    let res = run_held(mf6, dir, &log);
    slots.give();
    let text = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = std::fs::remove_file(&log);
    let secs = res?;
    if text.contains("Normal termination") {
        Ok(secs)
    } else {
        Err("did not terminate normally".into())
    }
}

fn run_held(mf6: &str, dir: &Path, log: &Path) -> Result<f64, String> {
    let start = Instant::now();
    let out = std::fs::File::create(log).map_err(|e| e.to_string())?;
    let mut child = Command::new(mf6)
        .current_dir(dir)
        .stdout(Stdio::from(out))
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Ok(start.elapsed().as_secs_f64());
        }
        if start.elapsed() > time_limit() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("took more than {} s", time_limit().as_secs()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Run the simulation folders `sims` under `root` in order; Ok(total seconds).
pub fn run_chain(mf6: &str, root: &Path, sims: &[String], slots: &Slots) -> Result<f64, String> {
    let mut total = 0.0;
    for s in sims {
        total += run(mf6, &root.join(s), slots).map_err(|e| format!("{s}: {e}"))?;
    }
    Ok(total)
}

/// Copy a folder tree.
pub fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), to)?;
        }
    }
    Ok(())
}

/// Files under `root` that are not in `inputs`, sorted; listing files are left out because
/// they hold run dates and times. Same rule as `outputs` in `golden_cache.py`.
pub fn outputs(root: &Path, inputs: &HashSet<String>) -> Vec<String> {
    let mut all = super::fnv::tree_files(root);
    all.retain(|f| !inputs.contains(f) && !f.to_ascii_lowercase().ends_with(".lst"));
    all
}

/// Simulation folders in `runall.bat` order, grouped by example (later simulations of an
/// example read the outputs of earlier ones). Same rule as `run_order` in golden.py.
pub fn run_order(root: &Path) -> Vec<(String, Vec<String>)> {
    let bat = std::fs::read_to_string(root.join("runall.bat")).unwrap_or_default();
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in bat.lines() {
        let Some(dir) = line.trim().strip_prefix("cd ") else {
            continue;
        };
        if dir.starts_with("..") {
            continue;
        }
        let dir = dir.trim().replace('\\', "/");
        let ex = dir.split('/').next().unwrap_or_default().to_string();
        match out.last_mut() {
            Some((e, sims)) if *e == ex => sims.push(dir),
            _ => out.push((ex, vec![dir])),
        }
    }
    out
}

/// Examples of `order` whose name contains `only` (all of them when None). Err when none is
/// left: a run that checks no example would pass.
pub fn narrow(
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

/// A scratch folder for one example, emptied first.
pub fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("flors_golden_rs").join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}
