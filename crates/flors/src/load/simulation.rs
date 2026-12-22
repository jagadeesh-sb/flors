//! Assemble a [`Simulation`] from `mfsim.nam`: time discretisation, models with their
//! packages, exchanges, and solution groups.
use super::{load_file, variant, Ctx};
use crate::package::Error;
use crate::sim::{Exchange, Model, Simulation, SolutionGroup};
use crate::value::{Tok, Value};
use std::path::Path;

fn text(t: &Tok) -> String {
    match t {
        Tok::Str(s) => s.clone(),
        other => crate::value::tok(other),
    }
}

fn word(r: &[Tok], i: usize, what: &str, file: &str) -> Result<String, Error> {
    r.get(i).map(text).ok_or_else(|| Error::Parse {
        file: file.into(),
        line: 0,
        msg: format!("a row has no {what}"),
    })
}

/// Integers per cell id for a discretisation file type.
fn cell_width(ftype: &str) -> Option<usize> {
    match ftype.to_ascii_uppercase().as_str() {
        "DIS6" => Some(3),
        "DISV6" | "DIS2D6" => Some(2),
        "DISU6" | "DISV2D6" | "DISV1D6" => Some(1),
        _ => None,
    }
}

fn load_model(mtype: &str, fname: &str, name: &str, dir: &Path) -> Result<Model, Error> {
    let plain = Ctx {
        dir,
        ncell: None,
        ncell_b: None,
    };
    let mut nam = load_file(&format!("{mtype}-nam"), fname, &plain)?;
    let rows = nam.get_rows("packages").unwrap_or_default();
    let ncell = rows
        .iter()
        .find_map(|r| r.first().and_then(|t| cell_width(&text(t))));
    let ctx = Ctx {
        dir,
        ncell,
        ncell_b: None,
    };
    let mut m = Model::new(mtype, name)?;
    for r in &rows {
        let ftype = word(r, 0, "file type", fname)?.to_ascii_lowercase();
        let pfile = word(r, 1, "file name", fname)?;
        let short = ftype.trim_end_matches('6');
        // Model-level utilities (OBS6 in a name file) have no model-type definition.
        let base = [format!("{mtype}-{short}"), format!("utl-{short}")]
            .into_iter()
            .find(|c| crate::dfn::spec(c).is_some())
            .unwrap_or(format!("{mtype}-{short}"));
        let mut p = load_file(&variant(&base, &dir.join(&pfile)), &pfile, &ctx)?;
        p.pname = r.get(2).map(text);
        m.packages.push(p);
    }
    nam.retain_blocks(|b| b != "packages");
    m.options = nam;
    Ok(m)
}

/// Read `mfsim.nam` in `dir` and every file it names into a [`Simulation`] whose workspace is
/// `dir`. Set `ws` to another folder before [`Simulation::write`] to write a copy there.
pub fn load_simulation(dir: impl AsRef<Path>) -> Result<Simulation, Error> {
    let dir = dir.as_ref();
    let plain = Ctx {
        dir,
        ncell: None,
        ncell_b: None,
    };
    let mut nam = load_file("sim-nam", "mfsim.nam", &plain)?;
    let Some(Value::Str(tdis)) = nam.get("tdis6").cloned() else {
        return Err(Error::Parse {
            file: "mfsim.nam".into(),
            line: 0,
            msg: "no TDIS6 file in the timing block".into(),
        });
    };
    let stem = Path::new(&tdis).file_stem().map(|s| s.to_string_lossy());
    let mut sim = Simulation::new(&stem.unwrap_or_default(), dir)?;
    sim.tdis = load_file("sim-tdis", &tdis, &plain)?;
    for r in nam.get_rows("models").unwrap_or_default() {
        let mtype = word(&r, 0, "model type", "mfsim.nam")?.to_ascii_lowercase();
        let fname = word(&r, 1, "model name file", "mfsim.nam")?;
        let name = word(&r, 2, "model name", "mfsim.nam")?;
        let mtype = mtype.trim_end_matches('6');
        sim.models.push(load_model(mtype, &fname, &name, dir)?);
    }
    for r in nam.get_rows("exchanges").unwrap_or_default() {
        let etype = word(&r, 0, "exchange type", "mfsim.nam")?;
        let efile = word(&r, 1, "exchange file", "mfsim.nam")?;
        let (a, b) = (
            word(&r, 2, "model", "mfsim.nam")?,
            word(&r, 3, "model", "mfsim.nam")?,
        );
        let width = |m: &str| {
            let model = sim.models.iter().find(|x| x.name.eq_ignore_ascii_case(m))?;
            let mut ftypes = model.packages.iter().map(|p| p.spec.ftype());
            ftypes.find_map(|f| cell_width(&f))
        };
        let ctx = Ctx {
            dir,
            ncell: width(&a),
            ncell_b: width(&b),
        };
        let comp = format!("exg-{}", etype.to_ascii_lowercase().replace(['6', '-'], ""));
        let package = load_file(&comp, &efile, &ctx)?;
        sim.exchanges.push(Exchange {
            etype,
            package,
            model_a: a,
            model_b: b,
        });
    }
    for g in nam.indices("solutiongroup") {
        let mxiter = match nam.get_in(g, "mxiter") {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        };
        let mut group = SolutionGroup {
            mxiter,
            solutions: Vec::new(),
        };
        for r in nam.get_rows_in(g, "solutiongroup").unwrap_or_default() {
            let stype = word(&r, 0, "solution type", "mfsim.nam")?.to_ascii_lowercase();
            let sfile = word(&r, 1, "solution file", "mfsim.nam")?;
            let comp = format!("sln-{}", stype.trim_end_matches('6'));
            let pkg = load_file(&comp, &sfile, &plain)?;
            group.solutions.push(sim.solutions.len());
            sim.solutions.push((pkg, r[2..].iter().map(text).collect()));
        }
        sim.solution_groups.push(group);
    }
    nam.retain_blocks(|b| b == "options");
    sim.options = nam;
    Ok(sim)
}
