//! What a package is called and which data files it carries.
use super::Package;
use crate::value::{Array, ExtFile, Value};
use std::path::Path;

fn claim(f: &mut ExtFile, dir: &Path) {
    let here = dir.join(&f.fname);
    if f.source.is_none() && here.is_file() {
        f.source = Some(here);
    }
}

fn claim_array(a: &mut Array, dir: &Path) {
    match a {
        Array::External(e) => claim(&mut e.file, dir),
        Array::Layered(ls) => ls.iter_mut().for_each(|l| claim_array(l, dir)),
        _ => {}
    }
}

impl Package {
    /// The package type FloPy uses: the component name after the dash, e.g. `chd` for
    /// `gwf-chd`, `rcha` for `gwf-rcha`, `obs` for `utl-obs`, `gwfgwf` for an exchange.
    pub fn package_type(&self) -> &str {
        let c = self.spec.component.as_str();
        c.split_once('-').map_or(c, |(_, t)| t)
    }

    /// Mark data files found in `dir` that have no source yet, so the next write copies
    /// them from there (a simulation moving to a new folder).
    pub(crate) fn claim_files(&mut self, dir: &Path) {
        for b in &mut self.blocks {
            if let Some(e) = &mut b.external {
                claim(&mut e.file, dir);
            }
            for (_, v) in &mut b.vars {
                if let Value::Array(a) = v {
                    claim_array(a, dir);
                }
            }
        }
        self.files.iter_mut().for_each(|f| claim(f, dir));
    }
}
