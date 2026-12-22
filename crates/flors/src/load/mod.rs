//! Load MODFLOW 6 input files back into flors: FloPy's `MFSimulation.load`.
//!
//! Every file is read by the rules of MODFLOW 6's own readers and matched against the
//! definition files, so a loaded simulation writes back to input MODFLOW 6 runs the same way.
mod array;
mod block;
mod lex;
mod simulation;
mod typing;

use crate::dfn;
use crate::package::{Error, Package};
use crate::value::{ExtFile, Tok, Value};
use std::path::Path;

pub use simulation::load_simulation;

/// Where a file sits and what its model's cell ids look like.
pub(crate) struct Ctx<'a> {
    /// Simulation folder: MODFLOW 6 opens every file name relative to it.
    pub(crate) dir: &'a Path,
    /// Integers per cell id in the owning model (3 for DIS, 2 for DISV, 1 for DISU).
    pub(crate) ncell: Option<usize>,
    /// Integers per cell id in an exchange's second model.
    pub(crate) ncell_b: Option<usize>,
}

/// Parse the text of one input file as `component` (e.g. "gwf-wel"). `dir` is the simulation
/// folder, for OPEN/CLOSE files; `ncelldim` is the number of integers in a cell id (3 for
/// DIS, 2 for DISV, 1 for DISU), `None` to keep cell ids as plain integers. Files the package
/// names with FILEIN are not read: use [`load_package`] for that.
pub fn parse_package(
    component: &str,
    fname: &str,
    text: &str,
    dir: &Path,
    ncelldim: Option<usize>,
) -> Result<Package, Error> {
    let ctx = Ctx {
        dir,
        ncell: ncelldim,
        ncell_b: None,
    };
    parse(component, fname, text, &ctx)
}

/// Read file `fname` in simulation folder `dir` as `component`, with the packages it names
/// (time series, observations, ...) as children.
pub fn load_package(
    component: &str,
    dir: &Path,
    fname: &str,
    ncelldim: Option<usize>,
) -> Result<Package, Error> {
    let ctx = Ctx {
        dir,
        ncell: ncelldim,
        ncell_b: None,
    };
    load_file(component, fname, &ctx)
}

fn parse(component: &str, fname: &str, text: &str, ctx: &Ctx) -> Result<Package, Error> {
    let mut pkg = Package::new(component, fname)?;
    let lines = lex::lines(text);
    for b in lex::blocks(&lines, fname)? {
        block::load_block(&mut pkg, &b, ctx, fname)?;
    }
    Ok(pkg)
}

pub(crate) fn load_file(component: &str, fname: &str, ctx: &Ctx) -> Result<Package, Error> {
    let path = ctx.dir.join(fname);
    let bytes = std::fs::read(&path).map_err(|e| Error::Parse {
        file: fname.into(),
        line: 0,
        msg: format!("cannot read {}: {e}", path.display()),
    })?;
    let mut pkg = parse(component, fname, &String::from_utf8_lossy(&bytes), ctx)?;
    for (key, name) in file_refs(&pkg) {
        let path = ctx.dir.join(&name);
        match child_component(component, &key) {
            Some(c) => {
                let c = variant(&c, &path);
                pkg.children.push(load_file(&c, &name, ctx)?);
            }
            // Files read as they are (heads from another run, NetCDF input) are copied when
            // present; outputs of an earlier simulation in the same run are not there yet.
            None if path.is_file() => pkg.files.push(ExtFile {
                fname: name,
                source: Some(path),
            }),
            None => {}
        }
    }
    Ok(pkg)
}

/// `(key, file)` for every `KEY FILEIN file` in the package, in file order.
fn file_refs(pkg: &Package) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut scan = |ts: &[Tok]| {
        for w in ts.windows(3) {
            if let [Tok::Str(k), Tok::Str(f), Tok::Str(n)] = w {
                if f.eq_ignore_ascii_case("filein") {
                    out.push((k.to_ascii_lowercase(), n.clone()));
                }
            }
        }
    };
    for (_, _, vars) in pkg.blocks() {
        for (_, v) in vars {
            match v {
                Value::Record(ts) => scan(ts),
                Value::Rows(rs) => rs.iter().for_each(|r| scan(r)),
                _ => {}
            }
        }
    }
    out
}

/// The component a FILEIN keyword names, e.g. `ts6` in any package is `utl-ts`, `mvr6` in a
/// GWF exchange is `gwf-mvr`, `tab6` in a lake package is `utl-laktab`.
fn child_component(parent: &str, key: &str) -> Option<String> {
    let k = key.strip_suffix('6')?;
    if k == "tab" {
        return match parent {
            "gwf-lak" => Some("utl-laktab".into()),
            "gwf-sfr" => Some("utl-sfrtab".into()),
            _ => None,
        };
    }
    let mtype = match parent.split_once('-') {
        Some(("exg", kind)) => &kind[..3],
        Some((m, _)) => m,
        None => parent,
    };
    [
        format!("utl-{k}"),
        format!("{mtype}-{k}"),
        format!("gwf-{k}"),
    ]
    .into_iter()
    .find(|c| dfn::spec(c).is_some())
}

/// The array form of a list package when its file asks for it: `RCH6` with READASARRAYS is
/// `gwf-rcha`, `CHD6` with READARRAYGRID is `gwf-chdg`, `SPC6` with READASARRAYS is `utl-spca`.
pub(crate) fn variant(component: &str, path: &Path) -> String {
    for suffix in ["a", "g"] {
        let c = format!("{component}{suffix}");
        let Some(k) = dfn::spec(&c).and_then(|s| s.array_switch()) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let lines = lex::lines(&text);
        let Ok(blocks) = lex::blocks(&lines, "") else {
            continue;
        };
        let on = blocks
            .iter()
            .filter(|b| b.name == "options")
            .flat_map(|b| &b.lines)
            .any(|l| l.words[0].text.eq_ignore_ascii_case(k));
        if on {
            return c;
        }
    }
    component.to_string()
}
