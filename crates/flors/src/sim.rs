//! A simulation: time discretisation, solutions and models, written with their name files.
use crate::package::{Error, Package};
use crate::value::{Tok, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A model (e.g. `gwf`) and its packages, in name-file order.
#[derive(Debug, Clone)]
pub struct Model {
    pub name: String,
    pub mtype: String,
    pub packages: Vec<Package>,
    pub options: Package,
}

impl Model {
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

#[derive(Debug, Clone)]
pub struct Simulation {
    pub name: String,
    pub ws: PathBuf,
    pub options: Package,
    pub tdis: Package,
    pub solutions: Vec<(Package, Vec<String>)>,
    pub models: Vec<Model>,
}

impl Simulation {
    pub fn new(name: &str, ws: impl AsRef<Path>) -> Result<Self, Error> {
        Ok(Simulation {
            name: name.into(),
            ws: ws.as_ref().to_path_buf(),
            options: Package::new("sim-nam", "mfsim.nam")?,
            tdis: Package::new("sim-tdis", &format!("{name}.tdis"))?,
            solutions: Vec::new(),
            models: Vec::new(),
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

    pub fn add_model(&mut self, mtype: &str, name: &str) -> Result<&mut Model, Error> {
        self.models.push(Model::new(mtype, name)?);
        Ok(self.models.last_mut().unwrap())
    }

    pub fn model(&mut self, name: &str) -> Option<&mut Model> {
        self.models.iter_mut().find(|m| m.name == name)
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
                    Tok::from(format!("{}.nam", m.name)),
                    Tok::from(m.name.as_str()),
                ]
            })
            .collect();
        nam.set("models", Value::Rows(models))?;
        nam.set("exchanges", Value::Rows(Vec::new()))?;
        let groups = self
            .solutions
            .iter()
            .map(|(p, ms)| {
                let mut r = vec![Tok::from(p.spec.ftype()), Tok::from(p.fname.as_str())];
                r.extend(ms.iter().map(|m| Tok::from(m.as_str())));
                r
            })
            .collect();
        nam.set_in(1, "solutiongroup", Value::Rows(groups))?;
        Ok(nam)
    }

    /// Write every input file into the workspace.
    pub fn write(&self) -> Result<(), Error> {
        std::fs::create_dir_all(&self.ws)?;
        self.sim_name_file()?.write(&self.ws)?;
        self.tdis.write(&self.ws)?;
        for (s, _) in &self.solutions {
            s.write(&self.ws)?;
        }
        for m in &self.models {
            m.name_file()?.write(&self.ws)?;
            for p in &m.packages {
                p.write(&self.ws)?;
            }
        }
        Ok(())
    }

    /// Run MODFLOW 6 in the workspace; true when it reports normal termination.
    pub fn run(&self, mf6: impl AsRef<Path>) -> Result<bool, Error> {
        let o = Command::new(mf6.as_ref()).current_dir(&self.ws).output()?;
        Ok(String::from_utf8_lossy(&o.stdout).contains("Normal termination"))
    }
}
