//! Build a small MODFLOW 6 model from nothing, write it, run it and read one head.
//!
//! The model is a well between two constant-head boundaries (the FloPy lesson 2 model).
//! Run with `cargo run --release --example build_and_run`; FLORS_MF6 names mf6.
use flors::{read_heads, Array, Simulation, Tok, Value};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mf6 = std::env::var("FLORS_MF6").map_err(|_| "set FLORS_MF6 to the mf6 program")?;
    let ws = std::env::temp_dir().join("flors_example_build");
    let (nrow, ncol) = (10, 20);

    let mut sim = Simulation::new("demo", &ws)?;
    sim.tdis
        .set("time_units", "seconds")?
        .set("nper", 1i64)?
        .set(
            "perioddata",
            Value::Rows(vec![vec![Tok::Num(1.0), Tok::Int(1), Tok::Num(1.0)]]),
        )?;
    sim.add_solution("ims", &["m"])?
        .set("complexity", "moderate")?
        .set("outer_dvclose", 1e-6)?
        .set("inner_dvclose", 1e-8)?
        .set("outer_maximum", 200i64)?
        .set("inner_maximum", 2000i64)?
        .set("linear_acceleration", "bicgstab")?;

    let m = sim.add_model("gwf", "m")?;
    m.add("dis")?
        .set("nlay", 1i64)?
        .set("nrow", nrow as i64)?
        .set("ncol", ncol as i64)?
        .set("delr", Array::Const(2000.0 / ncol as f64))?
        .set("delc", Array::Const(1000.0 / nrow as f64))?
        .set("top", Array::Const(0.0))?
        .set("botm", Array::Const(-30.0))?;
    m.add("npf")?
        .set("icelltype", Array::ConstInt(0))?
        .set("k", Array::Const(1e-4))?;
    m.add("ic")?.set("strt", Array::Const(-4.0))?;

    // Cell ids are zero-based (layer, row, column); flors writes them one-based.
    let chd: Vec<Vec<Tok>> = (0..nrow)
        .map(|r| vec![Tok::Cell(vec![0, r, 0]), Tok::Num(-5.0)])
        .chain((0..nrow).map(|r| vec![Tok::Cell(vec![0, r, ncol - 1]), Tok::Num(-3.0)]))
        .collect();
    m.add("chd")?
        .set_in(1, "stress_period_data", Value::Rows(chd))?;
    let well = vec![vec![Tok::Cell(vec![0, 5, 12]), Tok::Num(-0.005)]];
    m.add("wel")?
        .set_in(1, "stress_period_data", Value::Rows(well))?;
    let rch: Vec<f64> = (0..nrow * ncol)
        .map(|i| match i % ncol {
            0 => 0.0,
            c if c == ncol - 1 => 0.0,
            _ => 3e-9,
        })
        .collect();
    m.add("rcha")?.set_in(1, "recharge", Array::Values(rch))?;
    m.add("oc")?
        .set(
            "head_filerecord",
            Value::Record(vec!["HEAD".into(), "FILEOUT".into(), "m.hds".into()]),
        )?
        .set_in(
            1,
            "saverecord",
            Value::Rows(vec![vec!["SAVE".into(), "HEAD".into(), "LAST".into()]]),
        )?;

    sim.write()?;
    println!("wrote {}", ws.display());
    if !sim.run(&mf6)? {
        return Err(format!("MODFLOW 6 did not finish normally; see {}", ws.display()).into());
    }
    let heads = read_heads(ws.join("m.hds"))?;
    let last = heads.last().ok_or("the head file holds no records")?;
    println!(
        "head in the well cell (layer 1, row 6, column 13): {}",
        last.get(0, 5, 12)
    );
    Ok(())
}
