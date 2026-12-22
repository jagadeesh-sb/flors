//! Compare flors' outputs with the original run and with FloPy's run.
//!
//! Against the original: bytes per file; values where bytes differ; and every series hash
//! FloPy recorded for the original must equal flors' reading of the same file.
//! Against FloPy: bytes per file and hashes per series. With FloPy's run in the cache its
//! files are read with flors too, so every hash in the reference is checked and the
//! differences are exact. Without it, differences come from the reference: exact where flors
//! equals the original, unknown elsewhere.
use super::cache::Entry;
use super::diff::{self, Worst};
use super::fnv;
use super::refs::{RefFile, Reference};
use super::report::{Outcome, Output};
use super::series::{self, Series};
use std::path::Path;

/// The flors series named `name`.
fn find<'a>(s: &'a [Series], name: &str) -> Option<&'a Series> {
    s.iter().find(|x| x.name == name)
}

/// flors outputs against the original run in `orig`.
pub fn against_original(o: &mut Outcome, run: &Path, orig: &Entry, r: Option<&Reference>) {
    for f in &orig.files {
        o.original.files += 1;
        let (mine, theirs) = (run.join(f), orig.dir.join(f));
        let Some(out) = o.outputs.get(f).cloned() else {
            o.problems
                .push(format!("{f}: the original wrote it, flors' copy did not"));
            continue;
        };
        let same = std::fs::read(&mine).ok() == std::fs::read(&theirs).ok();
        if same {
            o.original.same += 1;
        } else {
            o.problems
                .push(format!("{f}: differs from the original run"));
            match diff::files(&mine, &theirs, &out.kind, f) {
                Ok(w) => o.original.worst.merge(&w),
                Err(e) => o.problems.push(format!("{f}: cannot compare: {e}")),
            }
        }
        if let Some(rf) = r.and_then(|r| r.files.get(f)) {
            check_original_reading(o, f, rf, &out, same, &theirs);
        }
    }
    let extra: Vec<_> = o
        .outputs
        .keys()
        .filter(|k| !orig.files.contains(k))
        .collect();
    if !extra.is_empty() {
        o.problems.push(format!(
            "flors' copy wrote outputs the original did not: {extra:?}"
        ));
    }
}

/// FloPy's reading of the original file (in the reference) must equal flors' reading.
fn check_original_reading(
    o: &mut Outcome,
    f: &str,
    rf: &RefFile,
    out: &Output,
    same: bool,
    orig: &Path,
) {
    if let Some(b) = &rf.original_bytes_fnv {
        if fnv::file(orig).ok().as_ref() != Some(b) {
            o.problems.push(format!(
                "{f}: the cached original is not the run the reference saw"
            ));
            return;
        }
    }
    let read;
    let mine = if same {
        &out.series
    } else {
        read = series::summarize(orig, &rf.kind).unwrap_or_default();
        &read
    };
    for rs in &rf.series {
        let Some(h) = &rs.original_hash else { continue };
        o.reader_checks += 1;
        if find(mine, &rs.name).map(|s| fnv::hex(s.hash)).as_ref() != Some(h) {
            o.problems.push(format!(
                "{f} {}: flors reads the original differently from FloPy",
                rs.name
            ));
        }
    }
}

/// flors outputs against FloPy's run: the reference, and the cached run when there is one.
pub fn against_flopy(o: &mut Outcome, run: &Path, r: &Reference, cached: Option<&Entry>) {
    o.flopy_mode = if cached.is_some() {
        "cached FloPy run"
    } else {
        "reference only"
    }
    .into();
    o.flopy_is_original = !r.files.is_empty()
        && r.only_in_original.is_empty()
        && r.files
            .values()
            .all(|f| f.original_bytes_fnv.as_ref() == Some(&f.bytes_fnv));
    for (f, rf) in &r.files {
        o.flopy.files += 1;
        consistent(o, f, rf);
        let Some(out) = o.outputs.get(f).cloned() else {
            o.notes
                .push(format!("{f}: FloPy's run wrote it, flors' did not"));
            continue;
        };
        let same = out.bytes_fnv == rf.bytes_fnv;
        o.flopy.same += usize::from(same);
        for rs in &rf.series {
            o.flopy.series += 1;
            let mine = find(&out.series, &rs.name);
            o.flopy.series_same += usize::from(mine.is_some_and(|s| fnv::hex(s.hash) == rs.hash));
        }
        match cached {
            Some(c) => cached_flopy(o, f, rf, &out, same, &run.join(f), &c.dir.join(f)),
            None if !same => from_reference(o, f, rf, &out),
            None => {}
        }
    }
    let extra = o
        .outputs
        .keys()
        .filter(|k| !r.files.contains_key(*k))
        .count();
    if extra > 0 {
        o.notes.push(format!(
            "{extra} outputs of flors' run are not in FloPy's run (golden.py found {} of the original's missing there)",
            r.only_in_original.len()
        ));
    }
}

/// A series' hash equals the original's exactly when its recorded difference is zero.
fn consistent(o: &mut Outcome, f: &str, rf: &RefFile) {
    for rs in &rf.series {
        let (Some(h), Some(d)) = (&rs.original_hash, &rs.diff) else {
            continue;
        };
        if (*h == rs.hash) != d.is_zero() {
            o.problems.push(format!(
                "{f} {}: reference inconsistent: hash {} the original's, difference {d:?}",
                rs.name,
                if *h == rs.hash {
                    "equals"
                } else {
                    "differs from"
                }
            ));
        }
    }
}

/// Read the cached FloPy file with flors: its hashes must be the reference's, and its values
/// give the exact difference.
fn cached_flopy(
    o: &mut Outcome,
    f: &str,
    rf: &RefFile,
    out: &Output,
    same: bool,
    mine: &Path,
    theirs: &Path,
) {
    if fnv::file(theirs).ok().as_ref() != Some(&rf.bytes_fnv) {
        o.problems.push(format!(
            "{f}: the cached FloPy output is not the run the reference saw"
        ));
        return;
    }
    // Same bytes as flors' file (checked above through the reference's hash): same series.
    let read = if same {
        out.series.clone()
    } else {
        series::summarize(theirs, &rf.kind).unwrap_or_default()
    };
    for rs in &rf.series {
        o.reader_checks += 1;
        if find(&read, &rs.name).map(|s| fnv::hex(s.hash)).as_ref() != Some(&rs.hash) {
            o.problems.push(format!(
                "{f} {}: hash in the reference does not match FloPy's run",
                rs.name
            ));
        }
    }
    if !same {
        match diff::files(mine, theirs, &out.kind, f) {
            Ok(w) => o.flopy.worst.merge(&w),
            Err(e) => o
                .problems
                .push(format!("{f}: cannot compare with FloPy's run: {e}")),
        }
    }
}

/// Without the cached run: where flors equals the original, FloPy's recorded difference from
/// the original is flors' difference from FloPy.
fn from_reference(o: &mut Outcome, f: &str, rf: &RefFile, out: &Output) {
    for rs in &rf.series {
        let mine = find(&out.series, &rs.name).map(|s| fnv::hex(s.hash));
        match (&rs.original_hash, &rs.diff) {
            (Some(h), Some(d)) if mine.as_ref() == Some(h) => o.flopy.worst.merge(&Worst {
                abs: d.abs,
                rel: d.rel,
                n_diff: d.n_diff as usize,
                nan_mismatch: d.nan_mismatch as usize,
                at: format!("{f} {}", rs.name),
                structure: d.structure.clone(),
            }),
            _ if mine.as_ref() == Some(&rs.hash) => {}
            _ => o
                .notes
                .push(format!("{f} {}: difference from FloPy unknown", rs.name)),
        }
    }
}
