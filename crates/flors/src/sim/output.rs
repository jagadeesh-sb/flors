//! Where a model's results land, read from its name file, OC and OBS packages, and
//! opened with the flors readers, as FloPy's `model.output`.
use super::{Model, Simulation};
use crate::output::{CellBudgetFile, HeadFile, ListBudget, ObsFile};
use crate::package::Package;
use crate::value::{Tok, Value};
use std::io;
use std::path::PathBuf;

/// Output files of one model, relative to the simulation folder.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelOutput {
    /// The simulation folder the names are relative to.
    pub ws: PathBuf,
    /// The model type without the 6, e.g. `gwf`.
    pub mtype: String,
    /// The listing file: the name file's LIST option, else `<name file stem>.lst`.
    pub list: String,
    /// True when the model has an OC package, so budget and layer files can be saved.
    pub oc: bool,
    /// The cell-by-cell budget file (OC BUDGET FILEOUT), when saved.
    pub budget: Option<String>,
    /// The budget CSV file (OC BUDGETCSV FILEOUT), when saved.
    pub budgetcsv: Option<String>,
    /// Other OC files by kind, in definition order: `head`, `concentration`,
    /// `temperature`, PRT `track` and `trackcsv`.
    pub layer_files: Vec<(String, Option<String>)>,
    /// Files of the OBS packages' continuous blocks, of the model and of its packages.
    pub obs: Vec<String>,
    /// The binary grid file FloPy's `zonebudget()` names: `<dis file>.grb` for GWF and GWT
    /// models whose DIS, DISV or DISU leaves NOGRB unset.
    pub grb: Option<String>,
}

/// The file a `*_filerecord` names: the word after FILEOUT.
fn fileout(v: &Value) -> Option<String> {
    let Value::Record(r) = v else { return None };
    let at = r
        .iter()
        .position(|t| matches!(t, Tok::Str(s) if s.eq_ignore_ascii_case("fileout")))?;
    r.get(at + 1)?.as_str().map(str::to_string)
}

fn obs_files(p: &Package, out: &mut Vec<String>) {
    if p.spec.component == "utl-obs" {
        out.extend(p.continuous_files());
    }
    p.children.iter().for_each(|c| obs_files(c, out));
}

impl Model {
    /// This model's output files, as FloPy's `model.output` names them.
    pub fn output(&self, ws: impl Into<PathBuf>) -> ModelOutput {
        let stem = self
            .options
            .fname
            .strip_suffix(".nam")
            .unwrap_or(&self.options.fname);
        let mut out = ModelOutput {
            ws: ws.into(),
            mtype: self.mtype.clone(),
            list: self
                .options
                .get_str("list")
                .map_or(format!("{stem}.lst"), str::to_string),
            oc: false,
            budget: None,
            budgetcsv: None,
            layer_files: Vec::new(),
            obs: Vec::new(),
            grb: None,
        };
        if matches!(self.mtype.as_str(), "gwf" | "gwt") {
            let dis = self
                .packages
                .iter()
                .find(|p| matches!(p.package_type(), "dis" | "disv" | "disu"));
            out.grb = dis
                .filter(|d| d.get("nogrb").is_none())
                .map(|d| format!("{}.grb", d.fname));
        }
        if let Some(oc) = self.packages.iter().find(|p| p.package_type() == "oc") {
            out.oc = true;
            for v in oc.spec.top_level("options") {
                let Some(kind) = v.name.strip_suffix("_filerecord") else {
                    continue;
                };
                let file = oc.get(&v.name).and_then(fileout);
                match kind {
                    "budget" => out.budget = file,
                    "budgetcsv" => out.budgetcsv = file,
                    _ => out.layer_files.push((kind.to_string(), file)),
                }
            }
        }
        self.packages
            .iter()
            .for_each(|p| obs_files(p, &mut out.obs));
        out
    }
}

impl ModelOutput {
    /// FloPy's `methods()`: `list()`, then, when the model has OC, `zonebudget()`,
    /// `budget()`, `budgetcsv()` and one per other file OC can save, whether saved or not.
    /// FloPy 3.12.0 leaves `list()` out for GWE and PRT models that have OC; flors keeps
    /// it, as their listing files exist too.
    pub fn methods(&self) -> Vec<String> {
        let mut m = vec!["list()".to_string()];
        if self.oc {
            m.extend(["zonebudget()", "budget()", "budgetcsv()"].map(String::from));
        }
        m.extend(self.layer_files.iter().map(|(k, _)| format!("{k}()")));
        m
    }

    /// The file of an OC kind (`head`, `concentration`, `temperature`, ...).
    pub fn layer_file(&self, kind: &str) -> Option<&str> {
        let f = self.layer_files.iter().find(|(k, _)| k == kind)?;
        f.1.as_deref()
    }

    /// Every output file named, relative to the simulation folder.
    pub fn files(&self) -> Vec<&str> {
        let mut f = vec![self.list.as_str()];
        f.extend(self.budget.as_deref());
        f.extend(self.budgetcsv.as_deref());
        f.extend(self.layer_files.iter().filter_map(|(_, x)| x.as_deref()));
        f.extend(self.obs.iter().map(String::as_str));
        f
    }

    fn path(&self, f: Option<&str>, what: &str) -> io::Result<PathBuf> {
        let f = f.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("the model saves no {what} file"),
            )
        })?;
        Ok(self.ws.join(f))
    }

    /// The head file (concentration for GWT, temperature for GWE), opened.
    pub fn head(&self) -> io::Result<HeadFile> {
        let f = self
            .layer_file("head")
            .or(self.layer_file("concentration"))
            .or(self.layer_file("temperature"));
        HeadFile::open(self.path(f, "head")?)
    }

    /// The cell-by-cell budget file, opened.
    pub fn budget_file(&self) -> io::Result<CellBudgetFile> {
        CellBudgetFile::open(self.path(self.budget.as_deref(), "budget")?)
    }

    /// The listing file's budget tables: volume for GWF, mass for GWT, energy for GWE.
    pub fn list_budget(&self) -> io::Result<ListBudget> {
        let key = match self.mtype.as_str() {
            "gwt" => Some("MASS BUDGET FOR ENTIRE MODEL"),
            "gwe" => Some("ENERGY BUDGET FOR ENTIRE MODEL"),
            _ => None,
        };
        ListBudget::open(self.ws.join(&self.list), key)
    }

    /// One observation output file (a name from [`ModelOutput::obs`]), opened.
    pub fn obs_file(&self, name: &str) -> io::Result<ObsFile> {
        let f = self.obs.iter().find(|o| o.eq_ignore_ascii_case(name));
        ObsFile::open(self.path(f.map(String::as_str), name)?)
    }
}

impl Simulation {
    /// The output files of model `name` in this simulation's folder.
    pub fn model_output(&self, name: &str) -> Option<ModelOutput> {
        Some(self.get_model(name)?.output(&self.ws))
    }
}
