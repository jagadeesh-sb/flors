//! A simulation: time discretisation, solutions, models and exchanges, written with their name
//! files.
mod lookup;
mod manage;
mod model;
mod output;

pub use model::Model;
pub use output::ModelOutput;

use crate::package::{Error, Package};
use crate::value::{Tok, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

/// An exchange between two models, e.g. `GWF6-GWF6` with its exchange file.
#[derive(Debug, Clone, PartialEq)]
pub struct Exchange {
    /// Exchange type as written in the simulation name file, e.g. `GWF6-GWT6`.
    pub etype: String,
    /// The exchange file.
    pub package: Package,
    /// First model (cellidm1 refers to it).
    pub model_a: String,
    /// Second model (cellidm2 refers to it).
    pub model_b: String,
}

/// Solutions solved together, with an optional outer iteration limit (MXITER).
#[derive(Debug, Clone, PartialEq)]
pub struct SolutionGroup {
    /// MXITER for the group, when given.
    pub mxiter: Option<i64>,
    /// Positions in [`Simulation::solutions`].
    pub solutions: Vec<usize>,
}

/// Everything MODFLOW 6 reads from one simulation folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Simulation {
    /// Simulation name, used to name new solution files.
    pub name: String,
    /// Folder the files are written to and MODFLOW 6 runs in.
    pub ws: PathBuf,
    /// Options of the simulation name file (`mfsim.nam`).
    pub options: Package,
    /// Time discretisation.
    pub tdis: Package,
    /// Solutions with the models each one solves.
    pub solutions: Vec<(Package, Vec<String>)>,
    /// Models in simulation name-file order.
    pub models: Vec<Model>,
    /// Exchanges between models.
    pub exchanges: Vec<Exchange>,
    /// Solution groups; empty means one group holding every solution.
    pub solution_groups: Vec<SolutionGroup>,
}

impl Simulation {
    /// An empty simulation named `name` that writes to `ws`.
    pub fn new(name: &str, ws: impl AsRef<Path>) -> Result<Self, Error> {
        Ok(Simulation {
            name: name.into(),
            ws: ws.as_ref().to_path_buf(),
            options: Package::new("sim-nam", "mfsim.nam")?,
            tdis: Package::new("sim-tdis", &format!("{name}.tdis"))?,
            solutions: Vec::new(),
            models: Vec::new(),
            exchanges: Vec::new(),
            solution_groups: Vec::new(),
        })
    }

    /// Add a solution (e.g. "ims") that solves the named models, written as `<sim>.ims`, or
    /// `<sim>_0.ims`, ... when that file is taken (FloPy's names). With solution groups set,
    /// it joins the last group.
    pub fn add_solution(&mut self, stype: &str, models: &[&str]) -> Result<&mut Package, Error> {
        if let Some(g) = self.solution_groups.len().checked_sub(1) {
            return self.add_solution_in(g, stype, models);
        }
        let taken = |f: &str| {
            self.packages()
                .iter()
                .any(|p| p.fname.eq_ignore_ascii_case(f))
        };
        let fname = manage::unique(&self.name, stype, taken);
        let pkg = Package::new(&format!("sln-{stype}"), &fname)?;
        self.solutions
            .push((pkg, models.iter().map(|s| s.to_string()).collect()));
        Ok(&mut self.solutions.last_mut().unwrap().0)
    }

    /// Add an empty model of type `mtype` (e.g. "gwf").
    pub fn add_model(&mut self, mtype: &str, name: &str) -> Result<&mut Model, Error> {
        self.models.push(Model::new(mtype, name)?);
        Ok(self.models.last_mut().unwrap())
    }

    /// The model called `name`, to change it.
    pub fn model(&mut self, name: &str) -> Option<&mut Model> {
        self.models.iter_mut().find(|m| m.name == name)
    }

    /// Every package of the simulation, child packages included, in write order.
    pub fn packages(&self) -> Vec<&Package> {
        fn walk<'a>(p: &'a Package, out: &mut Vec<&'a Package>) {
            out.push(p);
            p.children.iter().for_each(|c| walk(c, out));
        }
        let mut out = Vec::new();
        walk(&self.options, &mut out);
        walk(&self.tdis, &mut out);
        self.solutions.iter().for_each(|(s, _)| walk(s, &mut out));
        for m in &self.models {
            walk(&m.options, &mut out);
            m.packages.iter().for_each(|p| walk(p, &mut out));
        }
        self.exchanges
            .iter()
            .for_each(|e| walk(&e.package, &mut out));
        out
    }

    /// `mfsim.nam` as it is written: options, TDIS, models, exchanges and solution groups
    /// (FloPy's `sim.name_file`).
    pub fn sim_name_file(&self) -> Result<Package, Error> {
        let mut nam = self.options.clone();
        nam.set("tdis6", self.tdis.fname.as_str())?;
        let models = self
            .models
            .iter()
            .map(|m| {
                vec![
                    Tok::from(format!("{}6", m.mtype)),
                    Tok::from(m.options.fname.as_str()),
                    Tok::from(m.name.as_str()),
                ]
            })
            .collect();
        nam.set("models", Value::Rows(models))?;
        let exchanges = self
            .exchanges
            .iter()
            .map(|e| {
                vec![
                    Tok::from(e.etype.as_str()),
                    Tok::from(e.package.fname.as_str()),
                    Tok::from(e.model_a.as_str()),
                    Tok::from(e.model_b.as_str()),
                ]
            })
            .collect();
        nam.set("exchanges", Value::Rows(exchanges))?;
        let all = SolutionGroup {
            mxiter: None,
            solutions: (0..self.solutions.len()).collect(),
        };
        let groups = if self.solution_groups.is_empty() {
            std::slice::from_ref(&all)
        } else {
            &self.solution_groups[..]
        };
        for (g, group) in groups.iter().enumerate() {
            if let Some(n) = group.mxiter {
                nam.set_in(g + 1, "mxiter", n)?;
            }
            let rows = group
                .solutions
                .iter()
                .map(|&i| {
                    let (p, ms) = &self.solutions[i];
                    let mut r = vec![Tok::from(p.spec.ftype()), Tok::from(p.fname.as_str())];
                    r.extend(ms.iter().map(|m| Tok::from(m.as_str())));
                    r
                })
                .collect();
            nam.set_in(g + 1, "solutiongroup", Value::Rows(rows))?;
        }
        Ok(nam)
    }

    /// Write every input file into the workspace, and copy the data files packages name.
    /// Refused, with nothing written, when a package lacks a required variable
    /// ([`Package::missing_required`]).
    pub fn write(&self) -> Result<(), Error> {
        // Refuse before any file lands, so a failed write leaves no half simulation.
        for p in self.packages() {
            p.check_required()?;
        }
        std::fs::create_dir_all(&self.ws)?;
        self.sim_name_file()?.write(&self.ws)?;
        self.tdis.write(&self.ws)?;
        for (s, _) in &self.solutions {
            s.write(&self.ws)?;
        }
        for m in &self.models {
            m.name_file()?.write(&self.ws)?;
            let width = m.row_width();
            for p in &m.packages {
                p.write_rows(&self.ws, width)?;
            }
        }
        for e in &self.exchanges {
            e.package.write(&self.ws)?;
        }
        Ok(())
    }

    /// Run MODFLOW 6 in the workspace; true when it reports normal termination.
    pub fn run(&self, mf6: impl AsRef<Path>) -> Result<bool, Error> {
        let o = Command::new(mf6.as_ref()).current_dir(&self.ws).output()?;
        Ok(String::from_utf8_lossy(&o.stdout).contains("Normal termination"))
    }
}
