//! Calibration loop with flors from Rust, the Rust side of bench/scripts/calib_loop.py.
//!
//! flors-calib <example folder> <work folder> <mf6> <iterations> <head file name> <heads out>
//!
//! Loads the example once, then each iteration scales K of layer 1, writes the simulation,
//! runs MODFLOW 6 and reads the heads of the last time. Prints one JSON object with the
//! seconds of every step; the heads of every iteration go to <heads out> as raw f64 bytes.
use flors::{load_simulation, Array, HeadFile, Value};
use std::error::Error;
use std::time::Instant;

/// Seconds of each step of each iteration.
#[derive(Default)]
struct Steps {
    edit: Vec<f64>,
    write: Vec<f64>,
    run: Vec<f64>,
    read: Vec<f64>,
}

/// The same factor as calib_loop.py: 0.5 to just under 1.5 in equal steps.
fn factor(i: usize, n: usize) -> f64 {
    0.5 + i as f64 / n as f64
}

/// `x` rounded to 9 significant digits, as FloPy writes it and calib_loop.py rounds it.
fn nine_digits(x: f64) -> Result<f64, Box<dyn Error>> {
    Ok(format!("{x:.8e}").parse()?)
}

fn int(v: Option<&Value>, name: &str) -> Result<usize, Box<dyn Error>> {
    match v {
        Some(Value::Int(n)) => Ok(usize::try_from(*n)?),
        _ => Err(format!("DIS has no whole number {name}").into()),
    }
}

fn json_list(v: &[f64]) -> String {
    let parts: Vec<String> = v.iter().map(|x| format!("{x:?}")).collect();
    format!("[{}]", parts.join(","))
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 7 {
        return Err("usage: flors-calib <example> <work> <mf6> <n> <heads> <heads out>".into());
    }
    let (src, work, mf6, heads) = (&args[1], &args[2], &args[3], &args[5]);
    let n: usize = args[4].parse()?;

    let t0 = Instant::now();
    let mut sim = load_simulation(src)?;
    let load_s = t0.elapsed().as_secs_f64();
    sim.set_sim_path(work);
    let model = sim.models.first().ok_or("no model")?.name.clone();
    let gwf = sim.get_model_mut(&model).ok_or("no model")?;
    let dis = gwf.get_package("dis").ok_or("no DIS package")?;
    let per_layer = int(dis.get("nrow"), "nrow")? * int(dis.get("ncol"), "ncol")?;
    let cells = per_layer * int(dis.get("nlay"), "nlay")?;
    let npf = gwf.get_package("npf").ok_or("no NPF package")?;
    let k0 = npf.get_array("k", cells).ok_or("NPF has no K")?;

    let mut s = Steps::default();
    let mut kept = Vec::new();
    for i in 0..n {
        let t = Instant::now();
        let mut k = k0.clone();
        let f = factor(i, n);
        for v in &mut k[..per_layer] {
            *v = nine_digits(*v * f)?;
        }
        let gwf = sim.get_model_mut(&model).ok_or("no model")?;
        let npf = gwf.get_package_mut("npf").ok_or("no NPF package")?;
        npf.set("k", Array::Values(k))?;
        s.edit.push(t.elapsed().as_secs_f64());

        let t = Instant::now();
        sim.write()?;
        s.write.push(t.elapsed().as_secs_f64());

        let t = Instant::now();
        if !sim.run(mf6)? {
            return Err(format!("MODFLOW 6 did not end normally in iteration {i}").into());
        }
        s.run.push(t.elapsed().as_secs_f64());

        let t = Instant::now();
        let h = HeadFile::open(sim.ws.join(heads))?;
        let last = h.get_data_idx(h.len() - 1)?;
        s.read.push(t.elapsed().as_secs_f64());
        kept.extend(last.data.iter().flat_map(|v| v.to_le_bytes()));
    }
    std::fs::write(&args[6], kept)?;
    println!(
        "{{\"engine\": \"flors-rs\", \"import_s\": 0.0, \"load_s\": {load_s:?}, \
         \"edit_s\": {}, \"write_s\": {}, \"run_s\": {}, \"read_s\": {}}}",
        json_list(&s.edit),
        json_list(&s.write),
        json_list(&s.run),
        json_list(&s.read)
    );
    Ok(())
}
