//! Public surface: build, write, run and read a whole model. Needs mf6; set FLORS_MF6 to its
//! path, or FLORS_ALLOW_SKIP=1 to skip on purpose.
#[path = "fixtures/need.rs"]
mod need;

use flors::{read_heads, Array, Simulation, Tok, Value};

/// The well-between-boundaries model, the same as the FloPy benchmark.
pub fn lesson2(ws: &std::path::Path, nrow: usize, ncol: usize) -> Simulation {
    let mut sim = Simulation::new("bench", ws).unwrap();
    sim.tdis
        .set("time_units", "seconds")
        .unwrap()
        .set("nper", 1i64)
        .unwrap()
        .set(
            "perioddata",
            Value::Rows(vec![vec![Tok::Num(1.0), Tok::Int(1), Tok::Num(1.0)]]),
        )
        .unwrap();
    sim.add_solution("ims", &["m"])
        .unwrap()
        .set("complexity", "moderate")
        .unwrap()
        .set("outer_dvclose", 1e-6)
        .unwrap()
        .set("outer_maximum", 200i64)
        .unwrap()
        .set("inner_maximum", 2000i64)
        .unwrap()
        .set("inner_dvclose", 1e-8)
        .unwrap()
        .set("linear_acceleration", "bicgstab")
        .unwrap();
    let m = sim.add_model("gwf", "m").unwrap();
    m.add("dis")
        .unwrap()
        .set("nlay", 1i64)
        .unwrap()
        .set("nrow", nrow as i64)
        .unwrap()
        .set("ncol", ncol as i64)
        .unwrap()
        .set("delr", Array::Const(2000.0 / ncol as f64))
        .unwrap()
        .set("delc", Array::Const(1000.0 / nrow as f64))
        .unwrap()
        .set("top", Array::Const(0.0))
        .unwrap()
        .set("botm", Array::Const(-30.0))
        .unwrap();
    m.add("npf")
        .unwrap()
        .set("icelltype", Array::ConstInt(0))
        .unwrap()
        .set("k", Array::Const(1e-4))
        .unwrap();
    m.add("ic")
        .unwrap()
        .set("strt", Array::Const(-4.0))
        .unwrap();
    let chd: Vec<Vec<Tok>> = (0..nrow)
        .map(|r| vec![Tok::Cell(vec![0, r, 0]), Tok::Num(-5.0)])
        .chain((0..nrow).map(|r| vec![Tok::Cell(vec![0, r, ncol - 1]), Tok::Num(-3.0)]))
        .collect();
    m.add("chd")
        .unwrap()
        .set_in(1, "stress_period_data", Value::Rows(chd))
        .unwrap();
    let well = vec![vec![
        Tok::Cell(vec![0, nrow / 2, (ncol as f64 * 0.625) as usize]),
        Tok::Num(-0.005),
    ]];
    m.add("wel")
        .unwrap()
        .set_in(1, "stress_period_data", Value::Rows(well))
        .unwrap();
    let rch: Vec<f64> = (0..nrow * ncol)
        .map(|i| {
            if i % ncol == 0 || i % ncol == ncol - 1 {
                0.0
            } else {
                3e-9
            }
        })
        .collect();
    m.add("rcha")
        .unwrap()
        .set_in(1, "recharge", Array::Values(rch))
        .unwrap();
    m.add("oc")
        .unwrap()
        .set(
            "head_filerecord",
            Value::Record(vec!["HEAD".into(), "FILEOUT".into(), "m.hds".into()]),
        )
        .unwrap()
        .set_in(
            1,
            "saverecord",
            Value::Rows(vec![vec!["SAVE".into(), "HEAD".into(), "LAST".into()]]),
        )
        .unwrap();
    sim
}

#[test]
fn lesson2_matches_flopy() {
    let Some(mf6) = need::mf6() else {
        return;
    };
    let ws = std::env::temp_dir().join("flors_lesson2");
    let sim = lesson2(&ws, 10, 20);
    sim.write().unwrap();
    assert!(
        sim.run(&mf6).unwrap(),
        "MODFLOW 6 did not terminate normally; see {}",
        ws.display()
    );
    let h = read_heads(ws.join("m.hds")).unwrap();
    let well = h.last().unwrap().get(0, 5, 12);
    // FloPy 3.12.0 and ModelMuse 5.5 both give -4.609678444852525 for this cell.
    assert!(
        (well - (-4.609678444852525)).abs() < 1e-9,
        "well cell head {well}"
    );
}

/// Planted fault: pumping 20 percent more must move the head, or the check above proves nothing.
#[test]
fn changed_pumping_is_detected() {
    let Some(mf6) = need::mf6() else {
        return;
    };
    let ws = std::env::temp_dir().join("flors_lesson2_plant");
    let mut sim = lesson2(&ws, 10, 20);
    let wel = sim
        .model("m")
        .unwrap()
        .packages
        .iter_mut()
        .find(|p| p.fname == "m.wel")
        .unwrap();
    wel.set_in(
        1,
        "stress_period_data",
        Value::Rows(vec![vec![Tok::Cell(vec![0, 5, 12]), Tok::Num(-0.006)]]),
    )
    .unwrap();
    sim.write().unwrap();
    assert!(sim.run(&mf6).unwrap());
    let well = read_heads(ws.join("m.hds"))
        .unwrap()
        .last()
        .unwrap()
        .get(0, 5, 12);
    assert!(
        (well - (-4.609678444852525)).abs() > 0.1,
        "head did not respond: {well}"
    );
}

/// Without MODFLOW 6 or the examples these tests fail, unless the skip is wanted.
#[test]
fn a_test_without_mf6_or_examples_fails_unless_skips_are_allowed() {
    need::fail_unless_skips_allowed(&["lesson2_matches_flopy", "changed_pumping_is_detected"]);
}
