//! A simulation: time discretisation, solutions, models and exchanges, written with their name
//! files.
use crate::package::{Error, Package};
use crate::value::{Tok, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A model (e.g. `gwf`) and its packages, in name-file order.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// Model name, as in the simulation name file.
    pub name: String,
    /// Model type without the 6: gwf, gwt, gwe, prt, chf or olf.
    pub mtype: String,
    /// Packages in name-file order.
    pub packages: Vec<Package>,
    /// The model name file's options; its file name is the name file's name.
    pub options: Package,
}

impl Model {
    /// An empty model of type `mtype` (e.g. "gwf") whose name file is `<name>.nam`.
    pub fn new(mtype: &str, name: &str) -> Result<Self, Error> {
        let options = Package::new(&format!("{mtype}-nam"), &format!("{name}.nam"))?;
        Ok(Model {
            name: name.into(),
            mtype: mtype.into(),
            packages: Vec::new(),
            options,
        })
    }

    /// Add a package by its short type (e.g. "chd"); the file is named `<model>.<type>`,
    /// with a number added when the model already has a package of that type.
    pub fn add(&mut self, ptype: &str) -> Result<&mut Package, Error> {
        let comp = format!("{}-{ptype}", self.mtype);
        let n = self
            .packages
            .iter()
            .filter(|p| p.spec.component == comp)
            .count();
        let fname = if n == 0 {
            format!("{}.{ptype}", self.name)
        } else {
            format!("{}_{n}.{ptype}", self.name)
        };
        self.packages.push(Package::new(&comp, &fname)?);
        Ok(self.packages.last_mut().unwrap())
    }

    /// The first package of a component, e.g. `package("gwf-npf")`.
    pub fn package(&self, component: &str) -> Option<&Package> {
        self.packages.iter().find(|p| p.spec.component == component)
    }

    /// Values per grid row in this model's array input: NCOL for a structured grid, which
    /// MODFLOW 6 reads row by row; no limit for vertex and unstructured grids; 1 (one value
    /// per line, always safe) when the model has no discretisation package.
    pub fn row_width(&self) -> usize {
        for p in &self.packages {
            let c = p.spec.component.as_str();
            if c.ends_with("-dis") || c.ends_with("-dis2d") {
                if let Some(Value::Int(n)) = p.get("ncol") {
                    return (*n).max(1) as usize;
                }
            }
            if ["-disv", "-disu", "-disv1d", "-disv2d"]
                .iter()
                .any(|s| c.ends_with(s))
            {
                return usize::MAX;
            }
        }
        1
    }

    fn name_file(&self) -> Result<Package, Error> {
        let mut nam = self.options.clone();
        let rows = self
            .packages
            .iter()
            .map(|p| {
                let mut r = vec![Tok::from(p.spec.ftype()), Tok::from(p.fname.as_str())];
                if let Some(n) = &p.pname {
                    r.push(Tok::from(n.as_str()));
                }
                r
            })
            .collect();
        nam.set("packages", Value::Rows(rows))?;
        Ok(nam)
    }
}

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

    /// Add a solution (e.g. "ims") that solves the named models.
    pub fn add_solution(&mut self, stype: &str, models: &[&str]) -> Result<&mut Package, Error> {
        let fname = format!("{}.{stype}", self.name);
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

    fn sim_name_file(&self) -> Result<Package, Error> {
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
    pub fn write(&self) -> Result<(), Error> {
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
