//! Load an existing MODFLOW 6 simulation, change K in the top layer, write and run both the
//! untouched copy and the changed one, and report how far the heads moved.
//!
//! `cargo run --release --example load_edit_run -- <simulation folder>`; without a folder it
//! loads `ex-gwf-twri01` from FLORS_EXAMPLES. FLORS_MF6 names mf6.
use flors::{load_simulation, Array};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mf6 = std::env::var("FLORS_MF6").map_err(|_| "set FLORS_MF6 to the mf6 program")?;
    let dir = match std::env::args().nth(1) {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from(std::env::var("FLORS_EXAMPLES")?).join("ex-gwf-twri01"),
    };
    let original = load_simulation(&dir)?;
    let name = original.model_names()[0].clone();
    let model = original.get_model(&name).ok_or("no model")?;
    println!("model {name}: {}", model.package_names().join(", "));

    let (nlay, ncpl) = model.layer_shape().ok_or("the model has no DIS package")?;
    let mut changed = original.clone();
    let npf = changed
        .get_model_mut(&name)
        .and_then(|m| m.get_package_mut("npf"))
        .ok_or("the model has no NPF package")?;
    let k = npf.get_array("k", nlay * ncpl).ok_or("NPF has no K")?;
    println!("K of layer 1 before: {}", k[0]);
    let mut layers: Vec<Array> = (0..nlay)
        .map(|l| Array::Values(k[l * ncpl..(l + 1) * ncpl].to_vec()))
        .collect();
    layers[0] = Array::Values(k[..ncpl].iter().map(|v| v * 2.0).collect());
    npf.set("k", Array::Layered(layers))?;

    let base = std::env::temp_dir().join("flors_example_edit");
    let mut runs = Vec::new();
    for (label, mut sim) in [("original", original), ("k_doubled", changed)] {
        sim.set_sim_path(base.join(label));
        sim.write()?;
        if !sim.run(&mf6)? {
            return Err(format!("{label}: MODFLOW 6 did not finish normally").into());
        }
        let out = sim.model_output(&name).ok_or("no model output")?;
        runs.push(out.head()?.get_data_last()?);
    }
    let moved = runs[0]
        .data
        .iter()
        .zip(&runs[1].data)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    println!("largest head change after doubling K in layer 1: {moved:.6}");
    println!("written to {}", base.display());
    Ok(())
}
