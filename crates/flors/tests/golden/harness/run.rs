//! One example through flors: load, write, run MODFLOW 6 (the original runs alongside when
//! it is not cached), read every output, then compare and check input parity.
use super::cache::{self, Job};
use super::check;
use super::fnv;
use super::mf6::{self, Slots};
use super::parity::{self, Parity};
use super::refs::Reference;
use super::report::{Outcome, Output, Times};
use super::series;
use flors::{load_simulation, Simulation};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Paths and limits shared by every example.
pub struct Ctx {
    /// mf6 executable.
    pub mf6: String,
    /// Folder holding the examples.
    pub examples: PathBuf,
    /// Golden cache root.
    pub cache: PathBuf,
    /// Cap on concurrent mf6 processes.
    pub slots: Slots,
}

/// Load, write and run each simulation; the loaded originals are kept for input parity.
fn flors_run(
    ctx: &Ctx,
    sims: &[String],
    dst: &Path,
    t: &mut Times,
) -> Result<Vec<Simulation>, String> {
    let mut loaded = Vec::new();
    for s in sims {
        let t0 = Instant::now();
        let mut sim =
            load_simulation(ctx.examples.join(s)).map_err(|e| format!("load {s}: {e}"))?;
        t.load += t0.elapsed().as_secs_f64();
        sim.ws = dst.join(s);
        let t0 = Instant::now();
        sim.write().map_err(|e| format!("write {s}: {e}"))?;
        t.write += t0.elapsed().as_secs_f64();
        loaded.push(sim);
    }
    Ok(loaded)
}

/// Read every output file; kinds come from the reference, or by content for files it lacks.
fn read_outputs(o: &mut Outcome, dir: &Path, files: &[String], r: Option<&Reference>) {
    for f in files {
        let p = dir.join(f);
        let kind = r
            .and_then(|r| r.files.get(f))
            .map_or_else(|| series::classify(&p), |rf| rf.kind.clone());
        let bytes_fnv = fnv::file(&p).unwrap_or_default();
        let series = series::summarize(&p, &kind).unwrap_or_else(|e| {
            o.problems
                .push(format!("{f}: flors cannot read it as {kind}: {e}"));
            Vec::new()
        });
        o.outputs.insert(
            f.clone(),
            Output {
                kind,
                bytes_fnv,
                series,
            },
        );
    }
}

/// Run and check one example. `reference` is Err when there is none, which is a failure.
pub fn check_example(
    ctx: &Ctx,
    ex: &str,
    sims: &[String],
    reference: Result<Reference, String>,
) -> Outcome {
    let mut o = Outcome::new(ex);
    let r = reference.map_err(|e| o.problems.push(e)).ok();
    let key = match fnv::tree_key(&ctx.examples.join(ex)) {
        Ok(k) => k,
        Err(e) => {
            o.problems.push(format!("cannot hash the input: {e}"));
            return o;
        }
    };
    if let Some(r) = &r {
        o.flopy_status = r.flopy_status.clone();
        if r.example != ex {
            o.problems.push(format!("reference is for {}", r.example));
        }
        if r.input_key != key {
            o.problems.push(format!(
                "reference made from other input ({} here, {} in it)",
                key, r.input_key
            ));
        }
        if r.flopy_status != "ok" {
            o.notes
                .push(format!("FloPy: {} {}", r.flopy_status, r.flopy_error));
        }
    }
    let work = mf6::scratch(ex);
    let run = work.join("flors");
    let job = Job {
        mf6: &ctx.mf6,
        root: &ctx.cache,
        examples: &ctx.examples,
        example: ex,
        sims,
        key: &key,
    };
    let mut t = Times::default();
    // The original runs while flors loads, writes and runs its copy.
    let (orig, mine) = std::thread::scope(|sc| {
        let h = sc.spawn(|| cache::original(&job, &work, &ctx.slots));
        let mine = flors_run(ctx, sims, &run, &mut t).and_then(|loaded| {
            let inputs: HashSet<String> = fnv::tree_files(&run).into_iter().collect();
            t.mf6 = mf6::run_chain(&ctx.mf6, &run, sims, &ctx.slots)?;
            Ok((loaded, inputs))
        });
        (
            h.join()
                .unwrap_or_else(|_| Err("original run panicked".into())),
            mine,
        )
    });
    let orig = match orig {
        Ok(e) => e,
        // An example that cannot be compared is not a pass.
        Err(e) => {
            o.problems
                .push(format!("original run failed, nothing compared: {e}"));
            let _ = std::fs::remove_dir_all(&work);
            return o;
        }
    };
    if !orig.cached {
        o.notes.push(format!(
            "original run now and cached ({:.1} s of mf6)",
            orig.secs
        ));
    }
    let (loaded, inputs) = match mine {
        Ok(x) => x,
        Err(e) => {
            o.problems.push(format!("flors: {e}"));
            let _ = std::fs::remove_dir_all(&work);
            return o;
        }
    };
    let files = mf6::outputs(&run, &inputs);
    let t0 = Instant::now();
    read_outputs(&mut o, &run, &files, r.as_ref());
    t.read = t0.elapsed().as_secs_f64();
    o.times = Some(t);
    check::against_original(&mut o, &run, &orig, r.as_ref());
    if let Some(r) = r.as_ref().filter(|r| r.flopy_status == "ok") {
        let cached = cache::lookup(&ctx.cache, ex, &key, "flopy-output");
        check::against_flopy(&mut o, &run, r, cached.as_ref());
        input_parity(&mut o, ctx, ex, &key, sims, &loaded);
    }
    let _ = std::fs::remove_dir_all(&work);
    o
}

/// Load FloPy's written input with flors and compare its numbers with the original's.
fn input_parity(
    o: &mut Outcome,
    ctx: &Ctx,
    ex: &str,
    key: &str,
    sims: &[String],
    loaded: &[Simulation],
) {
    let Some(e) = cache::lookup(&ctx.cache, ex, key, "flopy-input") else {
        o.notes
            .push("FloPy's input is not in the cache: input parity not checked".into());
        return;
    };
    let mut p = Parity::default();
    for (s, orig) in sims.iter().zip(loaded) {
        match load_simulation(e.dir.join(s)) {
            Ok(theirs) => p.merge(&parity::compare(orig, &theirs)),
            Err(err) => o
                .problems
                .push(format!("flors cannot load FloPy's input of {s}: {err}")),
        }
    }
    if p.mismatched > 0 {
        o.problems.push(format!(
            "{} input numbers differ beyond FloPy's rounding: {:?}",
            p.mismatched, p.notes
        ));
    } else if p.unpaired > 0 {
        // Unpaired items hold no number to compare: shown, not failed.
        o.notes.push(format!(
            "{} input items unpaired: {:?}",
            p.unpaired, p.notes
        ));
    }
    o.parity = Some(p);
}
