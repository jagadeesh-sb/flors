//! What the tests that run MODFLOW 6 or read the official examples need from this machine.
//!
//! A test that returns early when they are missing is reported as passed though it checked
//! nothing, so a missing FLORS_MF6 or examples folder fails the test. FLORS_ALLOW_SKIP=1
//! skips those tests on purpose, and each skip is printed.
#![allow(dead_code)]
use std::path::{Path, PathBuf};
use std::process::Command;

const DEFAULT_EXAMPLES: &str =
    r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64\examples";

/// True when FLORS_ALLOW_SKIP=1 asks for tests that cannot run here to be skipped.
pub fn allow_skip() -> bool {
    std::env::var("FLORS_ALLOW_SKIP").is_ok_and(|v| v == "1")
}

fn skip<T>(why: String) -> Option<T> {
    assert!(
        allow_skip(),
        "{why}: set it, or FLORS_ALLOW_SKIP=1 to skip this test on purpose"
    );
    eprintln!("SKIPPED: {why}");
    None
}

/// The mf6 executable from FLORS_MF6; None only when it is unset and skips are allowed.
pub fn mf6() -> Option<String> {
    std::env::var("FLORS_MF6")
        .ok()
        .or_else(|| skip("FLORS_MF6 (path to mf6) is not set".into()))
}

/// The official examples folder: FLORS_EXAMPLES, else the `examples` folder of the MODFLOW 6
/// distribution FLORS_MF6 is in, else this machine's copy. None only when it holds no
/// runall.bat and skips are allowed.
pub fn examples() -> Option<PathBuf> {
    let beside_mf6 = std::env::var("FLORS_MF6").ok().and_then(|m| {
        let dist = Path::new(&m).parent()?.parent()?;
        Some(dist.join("examples")).filter(|p| p.join("runall.bat").exists())
    });
    let p = std::env::var("FLORS_EXAMPLES")
        .map(PathBuf::from)
        .ok()
        .or(beside_mf6)
        .unwrap_or_else(|| DEFAULT_EXAMPLES.into());
    if p.join("runall.bat").exists() {
        return Some(p);
    }
    skip(format!("no examples at {} (FLORS_EXAMPLES)", p.display()))
}

/// Run `test` of this test binary alone in a child process, with FLORS_MF6 unset and the
/// examples folder missing; true when it passed.
pub fn passes_without_mf6(test: &str, allow_skip: bool) -> bool {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args([test, "--exact", "--test-threads=1"])
        .env_remove("FLORS_MF6")
        .env(
            "FLORS_EXAMPLES",
            std::env::temp_dir().join("flors_no_examples"),
        );
    match allow_skip {
        true => c.env("FLORS_ALLOW_SKIP", "1"),
        false => c.env_remove("FLORS_ALLOW_SKIP"),
    };
    let out = c.output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    // A filter that matched nothing would pass without running the test.
    assert!(
        text.contains("running 1 test"),
        "{test} did not run: {text}"
    );
    out.status.success()
}

/// Each of `tests` fails without MODFLOW 6 and the examples, and passes as a wanted skip.
pub fn fail_unless_skips_allowed(tests: &[&str]) {
    for t in tests {
        assert!(
            !passes_without_mf6(t, false),
            "{t} passed with nothing to run"
        );
        assert!(passes_without_mf6(t, true), "{t} failed as a wanted skip");
    }
}
