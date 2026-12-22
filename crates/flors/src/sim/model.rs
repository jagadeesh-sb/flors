//! A model and its packages: adding, finding, naming, renaming and removing them the way
//! FloPy's `MFModel` does.
use crate::package::{Error, Package};
use crate::value::{Tok, Value};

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

/// `file` with `_n` put before its extension, as FloPy's `MFFileMgmt._build_file` does.
fn numbered(file: &str, n: usize) -> String {
    match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem}_{n}.{ext}"),
        _ => format!("{file}_{n}"),
    }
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

    /// Add a package named as FloPy 3.12.0 names it: package name `chd_0`, `chd_1`, ... for
    /// types a model may hold several of (the type itself otherwise), and file `<model>.chd`,
    /// then `<model>_0.chd`, `<model>_1.chd`, the first name not taken.
    pub fn add_flopy(&mut self, ptype: &str) -> Result<&mut Package, Error> {
        let comp = format!("{}-{ptype}", self.mtype);
        let mut p = Package::new(&comp, &format!("{}.{ptype}", self.name))?;
        let names = self.package_names();
        p.pname = Some(if p.spec.multi_package {
            let mut n = 0;
            while names.contains(&format!("{ptype}_{n}")) {
                n += 1;
            }
            format!("{ptype}_{n}")
        } else {
            ptype.to_string()
        });
        let taken = |f: &str| self.packages.iter().any(|q| q.fname == f);
        if taken(&p.fname) {
            let base = p.fname.clone();
            let mut n = 0;
            while taken(&numbered(&base, n)) {
                n += 1;
            }
            p.fname = numbered(&base, n);
        }
        self.packages.push(p);
        Ok(self.packages.last_mut().unwrap())
    }

    /// The first package of a component, e.g. `package("gwf-npf")`.
    pub fn package(&self, component: &str) -> Option<&Package> {
        self.packages.iter().find(|p| p.spec.component == component)
    }

    /// Package names as FloPy's `MFSimulation.load` gives them, in name-file order: the type
    /// (`dis`) for types a model holds once, even when the name file names it otherwise;
    /// for types it may hold several of, the name-file column, or `type_N` with N the first
    /// number no earlier package uses. FloPy also lists child packages (time series,
    /// observations); this lists name-file packages only.
    pub fn package_names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::with_capacity(self.packages.len());
        for p in &self.packages {
            let name = match &p.pname {
                Some(n) if p.spec.multi_package => n.clone(),
                None if p.spec.multi_package => {
                    let t = p.package_type();
                    let mut n = 0;
                    while out.contains(&format!("{t}_{n}")) {
                        n += 1;
                    }
                    format!("{t}_{n}")
                }
                _ => p.package_type().to_string(),
            };
            out.push(name);
        }
        out
    }

    /// Rename the name file to `<name>.nam` and the package files as FloPy's
    /// `rename_all_packages` does: the first package of a type keeps its extension
    /// (`<name>.<ext>`), the k-th (k from 2) becomes `<name>_k.<type>`.
    pub fn rename_all_packages(&mut self, name: &str) {
        self.options.fname = format!("{name}.nam");
        let mut seen: Vec<(String, usize)> = Vec::new();
        for p in &mut self.packages {
            let t = p.package_type().to_string();
            if let Some((_, k)) = seen.iter_mut().find(|(s, _)| *s == t) {
                *k += 1;
                p.fname = format!("{name}_{k}.{t}");
                continue;
            }
            let (dir, leaf) = match p.fname.rsplit_once(['/', '\\']) {
                Some((d, l)) => (format!("{d}/"), l.to_string()),
                None => (String::new(), p.fname.clone()),
            };
            let ext = match leaf.rsplit_once('.') {
                Some((_, e)) => e.to_string(),
                None => t.clone(),
            };
            p.fname = format!("{dir}{name}.{ext}");
            seen.push((t, 1));
        }
    }

    /// Write FloPy's default package names into every package that has none, so the name
    /// file carries the third column FloPy writes.
    pub fn set_flopy_names(&mut self) {
        let names = self.package_names();
        for (p, n) in self.packages.iter_mut().zip(names) {
            p.pname.get_or_insert(n);
        }
    }

    /// Layers and cells per layer of this model's grid, from its discretisation package:
    /// (nlay, nrow*ncol) for DIS, (nlay, ncpl) for DISV, (1, nodes) for DISU.
    pub fn layer_shape(&self) -> Option<(usize, usize)> {
        let int = |p: &Package, n: &str| match p.get(n) {
            Some(Value::Int(i)) if *i >= 0 => Some(*i as usize),
            _ => None,
        };
        for p in &self.packages {
            let shape = match p.package_type() {
                "dis" => (int(p, "nlay")?, int(p, "nrow")? * int(p, "ncol")?),
                "disv" => (int(p, "nlay")?, int(p, "ncpl")?),
                "disu" => (1, int(p, "nodes")?),
                _ => continue,
            };
            return Some(shape);
        }
        None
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

    /// The model name file as it is written: the options plus one PACKAGES row per package
    /// (FloPy's `model.name_file`).
    pub fn name_file(&self) -> Result<Package, Error> {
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
