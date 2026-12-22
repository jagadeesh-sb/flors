//! Shared test helpers: bit-exact hashes, the comparison tally and the mf6 case runner.
use crate::json::{self, J};
use flors::output::BudgetData;
use std::path::{Path, PathBuf};

pub const FIX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/readers");

/// Word-wise FNV-1a over 64-bit words; must match `fnv` in scripts/fixtures_readers.py.
pub fn fnv(words: impl IntoIterator<Item = u64>) -> String {
    let h = words.into_iter().fold(0xcbf29ce484222325u64, |h, w| {
        (h ^ w).wrapping_mul(0x100000001b3)
    });
    format!("{h:016x}")
}

pub fn fw(x: f64) -> u64 {
    if x.is_nan() {
        0x7ff8000000000000
    } else {
        x.to_bits()
    }
}

pub fn hf(v: &[f64]) -> String {
    fnv(v.iter().map(|&x| fw(x)))
}

pub fn hi(v: &[i64]) -> String {
    fnv(v.iter().map(|&x| x as u64))
}

pub fn hash_budget(d: &BudgetData) -> (String, usize, String) {
    match d {
        BudgetData::Array(v) => (hf(v), v.len(), String::new()),
        BudgetData::List(l) => {
            let mut w = Vec::new();
            for r in 0..l.q.len() {
                w.extend([
                    l.node[r] as i64 as u64,
                    l.node2[r] as i64 as u64,
                    fw(l.q[r]),
                ]);
                w.extend(l.aux.iter().map(|a| fw(a[r])));
            }
            let mut f = vec!["node".to_string(), "node2".into(), "q".into()];
            f.extend(l.aux_names.iter().cloned());
            (fnv(w), l.q.len(), f.join(","))
        }
    }
}

/// NaN-aware exact equality of two float lists.
pub fn same(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| fw(*x) == fw(*y))
}

/// Counts every comparison so the test can report how many agreed.
#[derive(Default)]
pub struct Tally(pub usize);

impl Tally {
    pub fn eq<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, got: T, want: T) {
        assert_eq!(got, want, "{what}");
        self.0 += 1;
    }
    pub fn floats(&mut self, what: &str, got: &[f64], want: &[f64]) {
        assert!(same(got, want), "{what}: flors {got:?} FloPy {want:?}");
        self.0 += 1;
    }
}

pub fn fixture(case: &str) -> J {
    json::parse(&std::fs::read_to_string(format!("{FIX}/{case}.json")).unwrap())
}

pub fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// Copy the case's example to a fresh folder named after `tag`, apply its patches and run
/// mf6 there. `None` when FLORS_MF6 is not set.
pub fn run_case(fx: &J, tag: &str) -> Option<PathBuf> {
    let Ok(mf6) = std::env::var("FLORS_MF6") else {
        eprintln!("FLORS_MF6 not set; skipping the MODFLOW 6 run");
        return None;
    };
    let examples = std::env::var("FLORS_EXAMPLES")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            Path::new(&mf6)
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("examples")
        });
    let example = fx.get("example").s();
    let ws = std::env::temp_dir().join(format!("flors_readers_{tag}"));
    let _ = std::fs::remove_dir_all(&ws);
    copy_dir(&examples.join(example), &ws);
    for p in fx.get("patches").strings() {
        std::fs::copy(Path::new(FIX).join(&p), ws.join(&p)).unwrap();
    }
    let out = std::process::Command::new(&mf6)
        .current_dir(&ws)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("Normal termination"),
        "mf6 failed in {}",
        ws.display()
    );
    Some(ws)
}

pub fn cells(j: &J) -> Vec<(usize, usize, usize)> {
    j.arr()
        .iter()
        .map(|c| (c.arr()[0].u(), c.arr()[1].u(), c.arr()[2].u()))
        .collect()
}

pub fn rows(j: &J) -> Vec<Vec<f64>> {
    j.arr().iter().map(J::floats).collect()
}

pub fn kk(j: &J) -> Vec<(i32, i32)> {
    j.arr()
        .iter()
        .map(|p| (p.arr()[0].i() as i32, p.arr()[1].i() as i32))
        .collect()
}
