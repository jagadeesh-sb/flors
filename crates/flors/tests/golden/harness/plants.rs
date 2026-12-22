//! Planted faults: each check of the golden test must fail on a reference, an example or an
//! input value that is wrong on purpose, or a pass proves nothing.
use super::parity;
use super::refs::{self, RefDiff, Reference};
use super::run::{self, Ctx};
use super::{cache, fnv, mf6};
use flors::{load_simulation, Array, Value};
use std::path::Path;

/// A small example for the planted runs.
const EX: &str = "ex-gwf-twri01";

/// A missing example and a missing reference are both caught.
pub fn missing_example_or_reference() {
    let names = refs::names(&refs::dir());
    let dir = refs::dir();
    assert!(!names.is_empty(), "no references in {}", dir.display());
    assert!(refs::coverage(&names, &names).is_ok());
    let mut fewer = names.clone();
    let gone = fewer.remove(0);
    let e = refs::coverage(&names, &fewer).unwrap_err();
    assert!(e.contains(&gone), "{e}");
    let e = refs::coverage(&fewer, &names).unwrap_err();
    assert!(e.contains("1 references have no example"), "{e}");
    let e = refs::load(&dir, "ex-no-such-example").unwrap_err();
    assert!(e.contains("run python scripts/golden.py"), "{e}");
}

/// Problems the golden check finds for `EX` with reference `r`.
fn problems(ctx: &Ctx, r: Result<Reference, String>) -> Vec<String> {
    let order = mf6::run_order(&ctx.examples);
    let sims = order
        .into_iter()
        .find(|(e, _)| e == EX)
        .expect("in runall.bat")
        .1;
    run::check_example(ctx, EX, &sims, r).problems
}

fn flip(h: &str) -> String {
    let last = if h.ends_with('0') { "1" } else { "0" };
    format!("{}{last}", &h[..h.len() - 1])
}

/// The reference with `change` applied to its first series that has an original hash.
fn planted(r: &Reference, change: impl Fn(&mut refs::RefSeries)) -> Reference {
    let mut r = r.clone();
    let all = r.files.values_mut().flat_map(|f| f.series.iter_mut());
    let s = all
        .into_iter()
        .find(|s| s.original_hash.is_some())
        .expect("a series to plant in");
    change(s);
    r
}

/// FloPy's hash changed alone: the reference now says FloPy differs from the original
/// while recording no difference.
fn hash_only(s: &mut refs::RefSeries) {
    s.hash = flip(&s.hash);
}

/// Changed hashes in a reference fail, with and without FloPy's run in the cache.
pub fn changed_reference_hash(ctx: &Ctx) {
    let r = refs::load(&refs::dir(), EX).unwrap();
    let clean = problems(ctx, Ok(r.clone()));
    assert!(clean.is_empty(), "untouched: {clean:?}");
    assert!(
        !problems(ctx, Ok(planted(&r, hash_only))).is_empty(),
        "changed hash passed"
    );
    let orig = planted(&r, |s| {
        s.original_hash = s.original_hash.as_deref().map(flip)
    });
    assert!(
        !problems(ctx, Ok(orig)).is_empty(),
        "changed original hash passed"
    );
    assert_eq!(
        problems(ctx, Err("no reference".into())),
        vec!["no reference".to_string()]
    );
    let key = fnv::tree_key(&ctx.examples.join(EX)).unwrap();
    if cache::lookup(&ctx.cache, EX, &key, "flopy-output").is_some() {
        // A changed hash with a matching recorded difference is consistent on paper; only
        // reading FloPy's cached run shows it is wrong. The same goes for a file hash.
        let told = planted(&r, |s| {
            s.hash = flip(&s.hash);
            s.diff = Some(RefDiff {
                abs: 1e-9,
                rel: 1e-9,
                n_diff: 1,
                nan_mismatch: 0,
                structure: None,
            });
        });
        assert!(
            !problems(ctx, Ok(told)).is_empty(),
            "consistent changed hash passed"
        );
        let mut bytes = r.clone();
        let f = bytes.files.values_mut().next().unwrap();
        f.bytes_fnv = flip(&f.bytes_fnv);
        assert!(
            !problems(ctx, Ok(bytes)).is_empty(),
            "changed file hash passed"
        );
    } else {
        eprintln!("{EX}: FloPy's run is not cached; the two plants that need it were not run");
    }
    // Without a cache only the reference is there, and the original runs now.
    let empty = mf6::scratch("plant-empty-cache");
    let bare = Ctx {
        mf6: ctx.mf6.clone(),
        examples: ctx.examples.clone(),
        cache: empty.clone(),
        slots: mf6::Slots::new(2),
        // These plants are about the hashes; parity without a cache has its own plant.
        allow_skip: true,
    };
    let clean = problems(&bare, Ok(r.clone()));
    assert!(clean.is_empty(), "untouched, no cache: {clean:?}");
    assert!(
        !problems(&bare, Ok(planted(&r, hash_only))).is_empty(),
        "no cache: changed hash passed"
    );
    let _ = std::fs::remove_dir_all(&empty);
}

/// The model's NPF package.
fn npf(sim: &mut flors::Simulation) -> &mut flors::Package {
    let m = &mut sim.models[0];
    m.packages
        .iter_mut()
        .find(|p| p.spec.component == "gwf-npf")
        .unwrap()
}

fn with_k(examples: &Path, k0: f64) -> flors::Simulation {
    let mut sim = load_simulation(examples.join(EX)).unwrap();
    npf(&mut sim)
        .set("k", Value::Array(Array::Values(vec![k0, 2.5, 1e-7])))
        .unwrap();
    sim
}

/// Input parity counts a FloPy-rounded value as rounded and a changed value as a mismatch,
/// both in memory and through a written file.
pub fn changed_input_number(examples: &Path) {
    if !examples.join(EX).exists() {
        eprintln!("no examples at {}; skipping", examples.display());
        return;
    }
    let a = with_k(examples, 1.234_567_890_123_45);
    let same = parity::compare(&a, &a.clone());
    assert!(
        same.exact > 0 && same.rounded + same.mismatched + same.unpaired == 0,
        "{same:?}"
    );
    // What FloPy writes for 1.23456789012345: 8 decimals.
    let r = parity::compare(&a, &with_k(examples, 1.234_567_89));
    assert_eq!((r.rounded, r.mismatched), (1, 0), "{r:?}");
    // One digit fewer is more than FloPy's rounding.
    let m = parity::compare(&a, &with_k(examples, 1.234_567_9));
    assert_eq!((m.rounded, m.mismatched), (0, 1), "{m:?}");
    // Integers have no rounding: a changed cell type is a mismatch.
    let mut b = a.clone();
    npf(&mut b)
        .set("icelltype", Value::Array(Array::ConstInt(7)))
        .unwrap();
    assert!(parity::compare(&a, &b).mismatched >= 1);
    assert!(parity::rounded(0.123_456_789_9, 0.123_456_79));
    assert!(parity::rounded(1.234_567_891e-5, 1.234_567_89e-5));
    assert!(!parity::rounded(0.5, 0.500_000_1));
    changed_number_in_a_file(examples);
}

/// Problems the parity verdict gives `EX` when FloPy's input is `theirs`.
fn parity_problems(orig: &flors::Simulation, theirs: &flors::Simulation) -> Vec<String> {
    parity::verdict(EX, Some(&parity::compare(orig, theirs)), false).0
}

/// Only the listed item of the listed example passes unpaired, and a missing cache passes
/// only when skips are allowed.
fn known_items_and_missing_cache() {
    let (ex, item) = parity::KNOWN_UNPAIRED[0];
    let p = parity::Parity {
        unpaired: 1,
        unpaired_items: vec![item.to_string()],
        ..Default::default()
    };
    assert!(parity::verdict(ex, Some(&p), false).0.is_empty());
    assert!(!parity::verdict(EX, Some(&p), false).0.is_empty());
    assert!(!parity::verdict(ex, None, false).0.is_empty());
    let (problems, notes) = parity::verdict(ex, None, true);
    assert!(problems.is_empty() && notes.len() == 1, "{notes:?}");
}

/// A package, list rows or a file name lost on FloPy's side holds no number that differs,
/// yet the input is not the same: each must fail input parity.
pub fn lost_input_fails_parity(examples: &Path) {
    let orig = load_simulation(examples.join(EX)).unwrap();
    assert_eq!(parity_problems(&orig, &orig.clone()), Vec::<String>::new());
    let mut no_wel = orig.clone();
    assert_eq!(no_wel.models[0].remove_package("wel").len(), 1);
    assert!(
        !parity_problems(&orig, &no_wel).is_empty(),
        "lost WEL passed"
    );
    let mut cut = orig.clone();
    let chd = cut.models[0].get_package_mut("chd").unwrap();
    let mut rows = chd.get_rows_in(1, "stress_period_data").unwrap();
    rows.truncate(1);
    chd.set_in(1, "stress_period_data", Value::Rows(rows))
        .unwrap();
    assert!(
        !parity_problems(&orig, &cut).is_empty(),
        "cut CHD rows passed"
    );
    let mut renamed = orig.clone();
    let oc = renamed.models[0].get_package_mut("oc").unwrap();
    let Some(Value::Record(mut head)) = oc.get("head_filerecord").cloned() else {
        panic!("no head file record: {:?}", oc.get("head_filerecord"));
    };
    *head.last_mut().unwrap() = flors::Tok::Str("other.hds".into());
    oc.set("head_filerecord", Value::Record(head)).unwrap();
    assert!(
        !parity_problems(&orig, &renamed).is_empty(),
        "renamed head file passed"
    );
    known_items_and_missing_cache();
}

/// A constant in a copy of the NPF file (K and K33 of layer 2), changed in its last written
/// digit, gives the only mismatches among all the example's numbers.
fn changed_number_in_a_file(examples: &Path) {
    let dir = mf6::scratch("plant-parity-file");
    mf6::copy_dir(&examples.join(EX), &dir).unwrap();
    let npf_file = dir.join(format!("{EX}.npf"));
    let text = std::fs::read_to_string(&npf_file).unwrap();
    let (from, to) = ("1.00000000E-08", "1.00000001E-08");
    let n = text.matches(from).count();
    assert_eq!(n, 2, "K and K33 of layer 2 hold the planted value");
    std::fs::write(&npf_file, text.replace(from, to)).unwrap();
    let orig = load_simulation(examples.join(EX)).unwrap();
    let p = parity::compare(&orig, &load_simulation(&dir).unwrap());
    assert_eq!((p.mismatched, p.unpaired), (n, 0), "{p:?}");
    assert!(p.exact > 100, "{p:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
