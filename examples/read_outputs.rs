//! Run a MODFLOW 6 simulation and read every kind of output it saves: heads, cell budgets,
//! the binary grid file and the listing-file budget.
//!
//! `cargo run --release --example read_outputs -- <simulation folder>`; without a folder it
//! uses `ex-gwf-twri01` from FLORS_EXAMPLES. FLORS_MF6 names mf6.
use flors::output::BudgetData;
use flors::{load_simulation, GrbFile, Selection};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mf6 = std::env::var("FLORS_MF6").map_err(|_| "set FLORS_MF6 to the mf6 program")?;
    let dir = match std::env::args().nth(1) {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from(std::env::var("FLORS_EXAMPLES")?).join("ex-gwf-twri01"),
    };
    let mut sim = load_simulation(&dir)?;
    let ws = std::env::temp_dir().join("flors_example_outputs");
    sim.set_sim_path(&ws);
    sim.write()?;
    if !sim.run(&mf6)? {
        return Err(format!("MODFLOW 6 did not finish normally; see {}", ws.display()).into());
    }
    let name = sim.model_names()[0].clone();
    let out = sim.model_output(&name).ok_or("no model")?;
    println!("output files: {}", out.files().join(", "));

    let heads = out.head()?;
    let last = heads.get_data_last()?;
    let (lo, hi) = last
        .data
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), h| (lo.min(*h), hi.max(*h)));
    println!(
        "heads: {} times, grid {} x {} x {}, last time from {lo} to {hi}",
        heads.times().len(),
        last.nlay,
        last.nrow,
        last.ncol
    );

    let cbc = out.budget_file()?;
    println!("budget terms: {}", cbc.record_names().join(", "));
    let flows = cbc.get_data(&Selection::text("FLOW-JA-FACE"))?;
    if let Some(BudgetData::Array(f)) = flows.last() {
        println!("FLOW-JA-FACE, last time: {} connection values", f.len());
    }
    for rec in cbc.get_data(&Selection::text("WEL"))? {
        if let BudgetData::List(l) = rec {
            let total: f64 = l.q.iter().sum();
            println!("WEL: {} wells, total rate {total}", l.node.len());
        }
    }

    let grb = GrbFile::open(ws.join(format!("{name}.dis.grb")))?;
    println!(
        "binary grid: shape {:?}, {} connections",
        grb.shape(),
        grb.nja().unwrap_or(0)
    );

    let list = out.list_budget()?;
    for term in ["TOTAL_IN", "TOTAL_OUT", "PERCENT_DISCREPANCY"] {
        let v = list.incremental(term).ok_or("term missing")?;
        println!("listing budget {term}, last step: {}", v[v.len() - 1]);
    }
    Ok(())
}
