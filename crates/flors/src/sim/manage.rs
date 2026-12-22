//! Finding, adding, renaming and removing a simulation's models, solutions, solution groups
//! and exchanges, as FloPy's `MFSimulation` does.
use super::{Exchange, Model, Simulation, SolutionGroup};
use crate::package::{Error, Package};
use std::path::{Path, PathBuf};

/// `<stem>.<ext>`, or `<stem>_0.<ext>`, `<stem>_1.<ext>`, ... when `taken` (FloPy's
/// `MFFileMgmt.unique_file_name`).
pub(crate) fn unique(stem: &str, ext: &str, taken: impl Fn(&str) -> bool) -> String {
    let first = format!("{stem}.{ext}");
    if !taken(&first) {
        return first;
    }
    (0..)
        .map(|n| format!("{stem}_{n}.{ext}"))
        .find(|f| !taken(f))
        .unwrap()
}

/// The exchange component for an exchange type: `GWF6-GWT6` is `exg-gwfgwt`.
fn exchange_component(etype: &str) -> String {
    format!("exg-{}", etype.to_ascii_lowercase().replace(['6', '-'], ""))
}

impl Simulation {
    /// The model called `name`, FloPy's `get_model`. Case is ignored, as in MODFLOW 6.
    pub fn get_model(&self, name: &str) -> Option<&Model> {
        self.models
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(name))
    }

    /// [`Simulation::get_model`], to change the model.
    pub fn get_model_mut(&mut self, name: &str) -> Option<&mut Model> {
        self.models
            .iter_mut()
            .find(|m| m.name.eq_ignore_ascii_case(name))
    }

    /// Model names in simulation name-file order, FloPy's `model_names`.
    pub fn model_names(&self) -> Vec<String> {
        self.models.iter().map(|m| m.name.clone()).collect()
    }

    /// Remove a model, the exchanges that name it and its place in every solution, as
    /// FloPy's `remove_model` does. Solutions left with no model stay.
    pub fn remove_model(&mut self, name: &str) -> Option<Model> {
        let i = self
            .models
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(name))?;
        let m = self.models.remove(i);
        let other = |x: &String| !x.eq_ignore_ascii_case(&m.name);
        self.exchanges
            .retain(|e| other(&e.model_a) && other(&e.model_b));
        for (_, models) in &mut self.solutions {
            models.retain(other);
        }
        Some(m)
    }

    /// Give a model's name file a new file name; false when there is no such model.
    pub fn rename_model_namefile(&mut self, model: &str, fname: &str) -> bool {
        match self.get_model_mut(model) {
            Some(m) => {
                m.options.fname = fname.into();
                true
            }
            None => false,
        }
    }

    fn file_taken(&self, f: &str) -> bool {
        self.packages()
            .iter()
            .any(|p| p.fname.eq_ignore_ascii_case(f))
    }

    /// Register an exchange (e.g. `GWF6-GWF6`) between two models, written as
    /// `<sim>.gwfgwf`. A second exchange of the type gets `<sim>_0.gwfgwf`: FloPy 3.12.0
    /// gives it the same file name and drops the first exchange.
    pub fn add_exchange(
        &mut self,
        etype: &str,
        model_a: &str,
        model_b: &str,
    ) -> Result<&mut Exchange, Error> {
        let comp = exchange_component(etype);
        let ext = comp.trim_start_matches("exg-").to_string();
        let fname = unique(&self.name, &ext, |f| self.file_taken(f));
        self.exchanges.push(Exchange {
            etype: etype.to_ascii_uppercase(),
            package: Package::new(&comp, &fname)?,
            model_a: model_a.into(),
            model_b: model_b.into(),
        });
        Ok(self.exchanges.last_mut().unwrap())
    }

    fn exchange_positions(&self, key: &str) -> Vec<usize> {
        let by_file = self
            .exchanges
            .iter()
            .position(|e| e.package.fname.eq_ignore_ascii_case(key));
        if let Some(i) = by_file {
            return vec![i];
        }
        let k = key.to_ascii_lowercase();
        (0..self.exchanges.len())
            .filter(|&i| {
                let e = &self.exchanges[i];
                e.package.package_type() == k || e.etype.eq_ignore_ascii_case(key)
            })
            .collect()
    }

    /// The exchange with file name `key`, or the first of type `key` (`gwfgwf` or
    /// `GWF6-GWF6`), FloPy's `get_exchange_file`.
    pub fn get_exchange(&self, key: &str) -> Option<&Exchange> {
        let i = *self.exchange_positions(key).first()?;
        Some(&self.exchanges[i])
    }

    /// [`Simulation::get_exchange`], to change the exchange.
    pub fn get_exchange_mut(&mut self, key: &str) -> Option<&mut Exchange> {
        let i = *self.exchange_positions(key).first()?;
        Some(&mut self.exchanges[i])
    }

    /// Remove the exchanges `key` names (one file name, or every exchange of a type).
    pub fn remove_exchange(&mut self, key: &str) -> Vec<Exchange> {
        let idx = self.exchange_positions(key);
        idx.into_iter()
            .rev()
            .map(|i| self.exchanges.remove(i))
            .rev()
            .collect()
    }

    /// Start a new solution group (a `BEGIN solutiongroup n` block) and return its position.
    /// When there were no groups, the solutions added so far become group 0 first, as they
    /// were written before.
    pub fn add_solution_group(&mut self, mxiter: Option<i64>) -> usize {
        if self.solution_groups.is_empty() && !self.solutions.is_empty() {
            self.solution_groups.push(SolutionGroup {
                mxiter: None,
                solutions: (0..self.solutions.len()).collect(),
            });
        }
        self.solution_groups.push(SolutionGroup {
            mxiter,
            solutions: Vec::new(),
        });
        self.solution_groups.len() - 1
    }

    /// Add a solution to solution group `group` (from [`Simulation::add_solution_group`]).
    pub fn add_solution_in(
        &mut self,
        group: usize,
        stype: &str,
        models: &[&str],
    ) -> Result<&mut Package, Error> {
        if group >= self.solution_groups.len() {
            let msg = format!("no solution group {group}; add it first");
            return Err(Error::Io(std::io::Error::other(msg)));
        }
        let stem = self.name.clone();
        let fname = unique(&stem, stype, |f| self.file_taken(f));
        let pkg = Package::new(&format!("sln-{stype}"), &fname)?;
        self.solutions
            .push((pkg, models.iter().map(|s| s.to_string()).collect()));
        let i = self.solutions.len() - 1;
        self.solution_groups[group].solutions.push(i);
        Ok(&mut self.solutions[i].0)
    }

    fn solution_position(&self, key: &str) -> Option<usize> {
        let s = &self.solutions;
        s.iter()
            .position(|(p, _)| p.fname.eq_ignore_ascii_case(key))
            .or_else(|| {
                let k = key.to_ascii_lowercase();
                s.iter().position(|(p, _)| p.package_type() == k)
            })
    }

    /// The solution with file name `key`, or the first of type `key` (`ims`, `ems`).
    pub fn get_solution(&self, key: &str) -> Option<&Package> {
        Some(&self.solutions[self.solution_position(key)?].0)
    }

    /// Remove the solution `key` names, with its models, from the simulation and its group.
    pub fn remove_solution(&mut self, key: &str) -> Option<(Package, Vec<String>)> {
        let i = self.solution_position(key)?;
        for g in &mut self.solution_groups {
            g.solutions.retain(|&s| s != i);
            g.solutions
                .iter_mut()
                .filter(|s| **s > i)
                .for_each(|s| *s -= 1);
        }
        Some(self.solutions.remove(i))
    }

    /// A simulation-level package by file name or type: `tdis`, a solution (`ims`) or an
    /// exchange (`gwfgwf`), FloPy's `MFSimulation.get_package`.
    pub fn get_package(&self, key: &str) -> Option<&Package> {
        let k = key.to_ascii_lowercase();
        if self.tdis.fname.eq_ignore_ascii_case(key) || k == "tdis" {
            return Some(&self.tdis);
        }
        if self.options.fname.eq_ignore_ascii_case(key) || k == "nam" {
            return Some(&self.options);
        }
        self.get_solution(key)
            .or_else(|| self.get_exchange(key).map(|e| &e.package))
    }

    /// Remove the solutions and exchanges `key` names. TDIS and the name file stay: MODFLOW 6
    /// cannot run without them.
    pub fn remove_package(&mut self, key: &str) -> Vec<Package> {
        let mut out = Vec::new();
        while let Some((p, _)) = self.remove_solution(key) {
            out.push(p);
        }
        out.extend(self.remove_exchange(key).into_iter().map(|e| e.package));
        out
    }

    /// Rename every file as FloPy's `rename_all_packages` does: `<name>.tdis`, solutions and
    /// exchanges `<name>.<type>` then `<name>_2.<type>`, ..., and each model's files as
    /// [`Model::rename_all_packages`]. As in FloPy, several models then share file names, so
    /// use it on one-model simulations or rename models one by one.
    pub fn rename_all_packages(&mut self, name: &str) {
        fn group<'a>(name: &str, ps: impl Iterator<Item = &'a mut Package>) {
            let mut seen: Vec<(String, usize)> = Vec::new();
            for p in ps {
                let t = p.package_type().to_string();
                let leaf = match seen.iter_mut().find(|(s, _)| *s == t) {
                    Some((_, k)) => {
                        *k += 1;
                        format!("{name}_{k}.{t}")
                    }
                    None => {
                        seen.push((t.clone(), 1));
                        format!("{name}.{t}")
                    }
                };
                p.fname = match p.fname.rsplit_once(['/', '\\']) {
                    Some((dir, _)) => format!("{dir}/{leaf}"),
                    None => leaf,
                };
            }
        }
        self.tdis.fname = format!("{name}.tdis");
        group(name, self.exchanges.iter_mut().map(|e| &mut e.package));
        group(name, self.solutions.iter_mut().map(|(p, _)| p));
        for m in &mut self.models {
            m.rename_all_packages(name);
        }
    }

    /// Move the simulation to folder `path`. Data files that sit in the old folder and were
    /// not loaded from elsewhere are marked to be copied from there on the next
    /// [`Simulation::write`], so the new folder gets them too (FloPy's `set_sim_path`).
    pub fn set_sim_path(&mut self, path: impl AsRef<Path>) {
        let old = self.ws.clone();
        self.visit_packages_mut(&mut |p| p.claim_files(&old));
        self.ws = path.as_ref().to_path_buf();
    }

    /// The simulation folder, FloPy's `sim_path`.
    pub fn sim_path(&self) -> &PathBuf {
        &self.ws
    }

    /// Call `f` on every package of the simulation, child packages included.
    pub(crate) fn visit_packages_mut(&mut self, f: &mut impl FnMut(&mut Package)) {
        fn walk(p: &mut Package, f: &mut impl FnMut(&mut Package)) {
            f(p);
            p.children.iter_mut().for_each(|c| walk(c, f));
        }
        walk(&mut self.options, f);
        walk(&mut self.tdis, f);
        self.solutions.iter_mut().for_each(|(s, _)| walk(s, f));
        for m in &mut self.models {
            walk(&mut m.options, f);
            m.packages.iter_mut().for_each(|p| walk(p, f));
        }
        self.exchanges
            .iter_mut()
            .for_each(|e| walk(&mut e.package, f));
    }
}
