//! Variables MODFLOW 6 cannot run without, checked before a file is written.
use super::{Error, Package};
use crate::dfn::Spec;

/// Marked required in the definition files, yet MODFLOW 6.8.2 runs the official examples
/// that leave them out: it reads them as optional counts.
const READ_AS_OPTIONAL: [(&str, &str); 3] = [
    ("gwf-lak", "noutlets"),
    ("gwf-lak", "ntables"),
    ("prt-prp", "nreleasetimes"),
];

/// Blocks whose required variables are checked. The definition files also mark solver
/// settings, SY and newer options required that MODFLOW 6 defaults, so only the blocks that
/// size and shape a model are checked: every `dimensions` block, and every block of the
/// discretisation and time packages. Name files are built by flors and not checked.
fn checked(spec: &Spec, block: &str) -> bool {
    let short = spec.component.split('-').nth(1).unwrap_or("");
    let shapes = short.starts_with("dis") || short == "tdis";
    block == "dimensions" || (shapes && block != "options")
}

impl Package {
    /// Required variables this package has no value for, such as NROW in DIS: those of
    /// the blocks that size and shape a model (every `dimensions` block, and the DIS,
    /// DISV, DISU and TDIS blocks). A block read from an OPEN/CLOSE file counts as complete.
    pub fn missing_required(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (bname, vars) in &self.spec.blocks {
            if !checked(self.spec, bname) || vars.iter().any(|v| v.block_variable) {
                continue;
            }
            let inst: Vec<_> = self.blocks.iter().filter(|b| &b.name == bname).collect();
            if inst.iter().any(|b| b.external.is_some()) {
                continue;
            }
            // The writer counts MAXBOUND from the rows when it is left out, as FloPy does.
            let skip = |n: &str| {
                n == "maxbound" || READ_AS_OPTIONAL.contains(&(self.spec.component.as_str(), n))
            };
            for v in self.spec.top_level(bname) {
                let have = inst
                    .iter()
                    .any(|b| b.vars.iter().any(|(n, _)| *n == v.name));
                if !v.optional && !have && !skip(&v.name) {
                    out.push(v.name.clone());
                }
            }
        }
        out
    }

    /// [`Package::missing_required`] as an error naming the file, for writing.
    pub fn check_required(&self) -> Result<(), Error> {
        let missing = self.missing_required();
        if missing.is_empty() {
            return Ok(());
        }
        Err(Error::Parse {
            file: self.fname.clone(),
            line: 0,
            msg: format!(
                "{} needs {} before it can be written",
                self.spec.component,
                missing.join(", ")
            ),
        })
    }
}
