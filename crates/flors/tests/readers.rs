//! Public surface: the MODFLOW 6 output readers, checked against FloPy 3.12.0.
//!
//! Each case runs an official MODFLOW 6 example (needs FLORS_MF6), reads its outputs with
//! flors and compares them with the fixture `scripts/fixtures_readers.py` saved from FloPy
//! on the same example. Both read the same doubles from the same bytes, so every check is
//! exact equality: values directly, large arrays through a hash of their IEEE 754 bits.
//! Listing-file budgets are the one exception by design: FloPy stores them as float32, so
//! flors' f64 is narrowed to f32 before the exact comparison.
#[path = "fixtures/readers/binary_checks.rs"]
mod binary_checks;
#[path = "fixtures/readers/json.rs"]
mod json;
#[path = "fixtures/need.rs"]
mod need;
#[path = "fixtures/readers/support.rs"]
mod support;
#[path = "fixtures/readers/synthetic.rs"]
mod synthetic;
#[path = "fixtures/readers/text_checks.rs"]
mod text_checks;

use binary_checks::{check_budget, check_head};
use flors::output::BudgetData;
use flors::{CellBudgetFile, GrbFile, HeadFile, ListBudget, ObsFile, Selection};
use json::J;
use std::io::ErrorKind;
use std::path::Path;
use support::*;
use text_checks::{check_csv, check_grb, check_list, check_obs};

fn check_case(case: &str) {
    let fx = fixture(case);
    let Some(ws) = run_case(&fx, case) else {
        return;
    };
    let mut t = Tally::default();
    type Check = fn(&Path, &J, &mut Tally);
    let parts: [(&str, Check); 6] = [
        ("heads", check_head),
        ("budgets", check_budget),
        ("grbs", check_grb),
        ("lists", check_list),
        ("obs", check_obs),
        ("csv", check_csv),
    ];
    for (key, check) in parts {
        for j in fx.get(key).arr() {
            check(&ws, j, &mut t);
        }
    }
    eprintln!(
        "{case}: {} checks equal to FloPy {}",
        t.0,
        fx.get("flopy").s()
    );
}

#[test]
fn dis_outputs_match_flopy() {
    check_case("dis");
}

#[test]
fn disv_outputs_match_flopy() {
    check_case("disv");
}

#[test]
fn disu_outputs_match_flopy() {
    check_case("disu");
}

#[test]
fn gwt_outputs_match_flopy() {
    check_case("gwt");
}

#[test]
fn gwe_outputs_match_flopy() {
    check_case("gwe");
}

/// Run `check` on one fixture entry and report whether it rejected the files.
fn rejects(check: fn(&Path, &J, &mut Tally), ws: &Path, j: &J) -> bool {
    let run = std::panic::AssertUnwindSafe(|| check(ws, j, &mut Tally::default()));
    std::panic::catch_unwind(run).is_err()
}

/// Planted faults on real output: one flipped bit in a head value, one in a budget value and
/// one changed digit in the listing file must each fail the FloPy comparison, or the exact
/// checks above prove nothing.
#[test]
fn planted_value_changes_fail_the_comparison() {
    let fx = fixture("disv");
    let Some(ws) = run_case(&fx, "plant_disv") else {
        return;
    };
    let (head, budget) = (&fx.get("heads").arr()[0], &fx.get("budgets").arr()[0]);
    let list = &fx.get("lists").arr()[0];
    assert!(!rejects(check_head, &ws, head), "unchanged heads must pass");
    assert!(
        !rejects(check_list, &ws, list),
        "unchanged listing file must pass"
    );
    let flip = |file: &str, at: usize| {
        let p = ws.join(file);
        let mut b = std::fs::read(&p).unwrap();
        b[at] ^= 1;
        std::fs::write(&p, b).unwrap();
    };
    // Byte 52 is the lowest byte of the first head; byte 64 of the first budget value.
    flip(head.get("file").s(), 52);
    assert!(
        rejects(check_head, &ws, head),
        "a one-ulp head change was not caught"
    );
    flip(budget.get("file").s(), 64);
    assert!(
        rejects(check_budget, &ws, budget),
        "a one-ulp budget change was not caught"
    );
    let lst = ws.join(list.get("file").s());
    let text = std::fs::read_to_string(&lst).unwrap();
    assert!(
        text.contains("118.2357"),
        "the planted number is not in the listing file"
    );
    std::fs::write(&lst, text.replacen("118.2357", "118.2358", 1)).unwrap();
    assert!(
        rejects(check_list, &ws, list),
        "a changed budget number was not caught"
    );
}

fn kind<T: std::fmt::Debug>(r: std::io::Result<T>) -> ErrorKind {
    r.expect_err("a planted fault was accepted").kind()
}

#[test]
fn truncated_files_are_errors() {
    let (h, b, g) = (
        synthetic::head_file(),
        synthetic::budget_file(),
        synthetic::grb_file(),
    );
    assert_eq!(HeadFile::from_bytes(h.clone()).unwrap().len(), 4);
    assert_eq!(CellBudgetFile::from_bytes(b.clone()).unwrap().len(), 6);
    assert_eq!(GrbFile::from_bytes(&g).unwrap().nodes(), Some(2));
    for cut in [1, 8, 30, 60] {
        assert_eq!(
            kind(HeadFile::from_bytes(h[..h.len() - cut].to_vec())),
            ErrorKind::InvalidData
        );
        assert_eq!(
            kind(CellBudgetFile::from_bytes(b[..b.len() - cut].to_vec())),
            ErrorKind::InvalidData
        );
        assert_eq!(
            kind(GrbFile::from_bytes(&g[..g.len() - cut])),
            ErrorKind::InvalidData
        );
    }
    let o = synthetic::obs_file();
    assert_eq!(ObsFile::from_binary(&o).unwrap().ntimes(), 2);
    // FloPy drops a partial last row of a binary observation file; a cut header is an error.
    assert_eq!(ObsFile::from_binary(&o[..o.len() - 4]).unwrap().ntimes(), 1);
    assert_eq!(
        kind(ObsFile::from_binary(&o[..120])),
        ErrorKind::InvalidData
    );
}

#[test]
fn wrong_record_name_or_time_is_an_error() {
    let b = CellBudgetFile::from_bytes(synthetic::budget_file()).unwrap();
    assert_eq!(
        kind(b.get_data(&Selection::text("NOT-A-TERM"))),
        ErrorKind::NotFound
    );
    let wrong_pak = Selection {
        paknam2: Some("WEL-B".into()),
        ..Default::default()
    };
    assert_eq!(kind(b.get_data(&wrong_pak)), ErrorKind::NotFound);
    assert_eq!(kind(b.get_data(&Selection::default())), ErrorKind::NotFound);
    assert!(b
        .get_data(&Selection::text("WEL").at_totim(7.0))
        .unwrap()
        .is_empty());
    let h = HeadFile::from_bytes(synthetic::head_file()).unwrap();
    assert_eq!(kind(h.get_data_totim(3.0)), ErrorKind::NotFound);
    assert_eq!(kind(h.get_data_kstpkper(5, 0)), ErrorKind::NotFound);
    assert_eq!(kind(h.get_ts(&[(2, 0, 0)])), ErrorKind::NotFound);
}

#[test]
fn non_compact_or_unknown_budget_records_are_refused() {
    let full = synthetic::budget_array(1, "STO-SS", 1, &[1.0, 2.0, 3.0]);
    assert_eq!(
        kind(CellBudgetFile::from_bytes(full)),
        ErrorKind::InvalidData
    );
    let mut odd = synthetic::budget_array(1, "STO-SS", -1, &[1.0, 2.0, 3.0]);
    odd[36] = 4;
    assert_eq!(
        kind(CellBudgetFile::from_bytes(odd)),
        ErrorKind::InvalidData
    );
}

/// FloPy matches a name as an upper-cased substring of the stored names, first hit wins, and
/// picks times with numpy's isclose; a full3D `q` sums entries starting from 0.0.
#[test]
fn budget_selection_and_full3d_follow_flopy() {
    let b = CellBudgetFile::from_bytes(synthetic::budget_file()).unwrap();
    assert_eq!(b.get_indices(&Selection::text("sto")).unwrap(), vec![0, 3]);
    assert_eq!(
        b.get_indices(&Selection::text("WEL").at_totim(2.0 + 1e-6))
            .unwrap(),
        vec![5]
    );
    assert!(b
        .get_indices(&Selection::text("WEL").at_totim(2.001))
        .unwrap()
        .is_empty());
    assert_eq!(b.package_names(true), vec!["", "WEL-A"]);
    let BudgetData::List(l) = b.get_record(2).unwrap() else {
        panic!("WEL is a list record")
    };
    assert_eq!(l.column("sat"), Some(&[0.1, 0.2, 0.3][..]));
    let q = b.full3d(2, "q").unwrap();
    assert_eq!(q, vec![Some(0.0), Some(3.75), None]);
    assert!(
        q[0].unwrap().is_sign_positive(),
        "0.0 + -0.0 must be +0.0 as in numpy"
    );
    assert_eq!(
        b.full3d(2, "sat").unwrap(),
        vec![Some(0.1), Some(0.3), None]
    );
    assert_eq!(kind(b.full3d(2, "nope")), ErrorKind::NotFound);
    let ts = b.get_ts("WEL", &[(0, 0, 1), (0, 0, 2)]).unwrap();
    assert_eq!(ts[1][..2], [2.0, 3.75]);
    assert!(ts[1][2].is_nan());
}

#[test]
fn head_layers_times_and_nodata_follow_flopy() {
    let h = HeadFile::from_bytes(synthetic::head_file()).unwrap();
    assert_eq!((h.nlay(), h.nrow(), h.ncol()), (2, 1, 3));
    assert_eq!(h.times(), &[1.0, 2.0]);
    assert_eq!(h.kstpkper(), vec![(0, 0), (1, 0)]);
    assert_eq!(h.get_data_last().unwrap().get(1, 0, 0), -9999.0);
    assert!(h.get_alldata(-9999.0).unwrap()[1].get(1, 0, 0).is_nan());
    assert_eq!(
        h.get_ts(&[(1, 0, 2)]).unwrap(),
        vec![vec![1.0, 6.0], vec![2.0, 12.0]]
    );
    assert_eq!(
        h.get_data_idx(1).unwrap().data,
        vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]
    );
}

const LIST: &str = "  VOLUME BUDGET FOR ENTIRE MODEL AT END OF TIME STEP    1, STRESS PERIOD   1
           IN:                                      IN:
                 CHD =         118.2357                   CHD =          18.2357     CHD-LEFT
                 CHD =       1.0000-100                   CHD =           0.0000     CHD-RIGHT
            TOTAL IN =         118.2357              TOTAL IN =          18.2357
          OUT:                                     OUT:
                 CHD =           0.0000                   CHD =           0.0000     CHD-LEFT
           TOTAL OUT =           0.0000             TOTAL OUT =           0.0000
            IN - OUT =         118.2357              IN - OUT =          18.2357
 PERCENT DISCREPANCY =         200.00     PERCENT DISCREPANCY =         200.00

         TIME SUMMARY AT END OF TIME STEP    1 IN STRESS PERIOD    1
                    SECONDS     MINUTES      HOURS       DAYS        YEARS
                    -----------------------------------------------------------
   TIME STEP LENGTH  86400.      1440.0      24.000      1.0000     2.73785E-03
 STRESS PERIOD TIME  86400.      1440.0      24.000      1.0000     2.73785E-03
         TOTAL TIME  86400.      1440.0      24.000      1.0000     2.73785E-03
";

#[test]
fn listing_budget_names_and_numbers_follow_flopy() {
    let l = ListBudget::from_text(LIST, None).unwrap();
    let names = [
        "CHD_IN",
        "CHD2_IN",
        "TOTAL_IN",
        "CHD_OUT",
        "TOTAL_OUT",
        "IN-OUT",
        "PERCENT_DISCREPANCY",
    ];
    assert_eq!(l.entries, names);
    // FloPy reads 1.0-100 too, then its float32 storage turns it into 0.0.
    assert_eq!(l.cumulative("CHD2_IN").unwrap(), vec![1.0e-100]);
    assert_eq!(1.0e-100_f64 as f32, 0.0);
    assert_eq!(l.incremental("CHD_IN").unwrap(), vec![18.2357]);
    assert_eq!(
        (l.totim.clone(), l.tslen.clone(), l.kstpkper.clone()),
        (vec![1.0], vec![1.0], vec![(0, 0)])
    );
    // A key that is not in the file gives an empty, invalid budget, as FloPy's isvalid.
    assert!(
        !ListBudget::from_text(LIST, Some("MASS BUDGET FOR ENTIRE MODEL"))
            .unwrap()
            .is_valid()
    );
    let broken = LIST.replace(
        "TOTAL TIME  86400.      1440.0      24.000      1.0000",
        "TOTAL TIME  x",
    );
    let b = ListBudget::from_text(&broken, None).unwrap();
    assert!(b.totim[0].is_nan() && b.tslen[0].is_nan());
}

#[test]
fn csv_columns_follow_flopy() {
    let o = ObsFile::from_csv_text("time,A,A,KPER\n1.0,2.5,3.5,4\n2.0,,1e-3,5\n").unwrap();
    assert_eq!(o.columns, ["totim", "A", "A_1", "KPER"]);
    assert_eq!(o.obsnames(), ["A", "A_1", "KPER"]);
    assert!(o.column("A").unwrap()[1].is_nan());
    assert_eq!(o.row_at(2.0).unwrap()[2..], [1e-3, 5.0]);
    // Deliberate difference: FloPy silently drops the extra column, flors refuses the row.
    assert_eq!(
        kind(ObsFile::from_csv_text("time,A\n1.0,2.0,3.0\n")),
        ErrorKind::InvalidData
    );
    assert_eq!(
        kind(ObsFile::from_csv_text("A,B\n1.0,2.0\n")),
        ErrorKind::InvalidData
    );
}

/// Without MODFLOW 6 or the examples these tests fail, unless the skip is wanted.
#[test]
fn a_test_without_mf6_or_examples_fails_unless_skips_are_allowed() {
    need::fail_unless_skips_allowed(&[
        "dis_outputs_match_flopy",
        "planted_value_changes_fail_the_comparison",
    ]);
}
