//! Render a package as MODFLOW 6 text and write it, its child packages and its data files.
use super::{BlockData, Error, Package};
use crate::dfn::VarSpec;
use crate::value::{num, quote, row, write_array_rows, Array, ExtFile, Value};
use std::fmt::Write;
use std::path::Path;

impl Package {
    /// Largest list length over all period blocks: what MAXBOUND must be at least.
    fn max_rows(&self) -> usize {
        self.blocks
            .iter()
            .filter(|b| b.index().is_some())
            .flat_map(|b| b.vars.iter())
            .map(|(_, v)| if let Value::Rows(r) = v { r.len() } else { 0 })
            .max()
            .unwrap_or(0)
    }

    /// Values per grid row when nothing else is known: a structured DIS knows its own NCOL;
    /// any other package writes one value per line, which every MODFLOW 6 reader accepts.
    fn own_width(&self) -> usize {
        let structured = ["-dis", "-dis2d"]
            .iter()
            .any(|s| self.spec.component.ends_with(s));
        match self.get("ncol") {
            Some(Value::Int(n)) if structured && *n > 0 => *n as usize,
            _ => 1,
        }
    }

    /// The full text of the input file.
    pub fn render(&self) -> String {
        self.render_rows(self.own_width())
    }

    /// The text with grid arrays broken into rows of `width` values (see
    /// [`write_array_rows`]).
    pub fn render_rows(&self, width: usize) -> String {
        let mut out = format!(
            "# {} written by flors {}\n",
            self.spec.component,
            env!("CARGO_PKG_VERSION")
        );
        let mut blocks = self.blocks.clone();
        // MAXBOUND is derived from the data when the user left it out, as FloPy does.
        if self.spec.var("maxbound").is_some()
            && !blocks
                .iter()
                .any(|b| b.vars.iter().any(|(n, _)| n == "maxbound"))
        {
            let n = self.max_rows().max(1) as i64;
            blocks.push(BlockData {
                name: "dimensions".into(),
                header: Vec::new(),
                vars: vec![("maxbound".into(), Value::Int(n))],
                external: None,
            });
        }
        // An array-form package is only read as arrays when its option keyword is present.
        if let Some(k) = self.spec.array_switch() {
            match blocks.iter_mut().find(|b| b.name == "options") {
                Some(b) if b.vars.iter().any(|(n, _)| n == k) => {}
                Some(b) => b.vars.push((k.into(), Value::Flag(true))),
                None => blocks.push(BlockData {
                    name: "options".into(),
                    header: Vec::new(),
                    vars: vec![(k.into(), Value::Flag(true))],
                    external: None,
                }),
            }
        }
        for (bname, _) in &self.spec.blocks {
            let mut inst: Vec<&BlockData> = blocks.iter().filter(|b| &b.name == bname).collect();
            // Only numbered blocks are put in order; TAS times and OBS files keep file order,
            // since a time such as `5` would otherwise sort apart from `0.0` and `10.0`.
            if self.spec.is_numbered(bname) {
                inst.sort_by_key(|b| b.index());
            }
            // Options blocks are written even when empty, as MODFLOW expects them first.
            if inst.is_empty() && bname == "options" {
                out.push_str("\nBEGIN options\nEND options\n");
            }
            for b in inst {
                let head = if b.header.is_empty() {
                    bname.clone()
                } else {
                    format!("{bname}  {}", row(&b.header))
                };
                writeln!(out, "\nBEGIN {head}").unwrap();
                if let Some(e) = &b.external {
                    let mut line = format!("  OPEN/CLOSE  {}", quote(&e.file.fname));
                    if !e.options.is_empty() {
                        write!(line, "  {}", row(&e.options)).unwrap();
                    }
                    writeln!(out, "{line}").unwrap();
                } else {
                    for v in self.spec.top_level(bname) {
                        if let Some((_, val)) = b.vars.iter().find(|(n, _)| *n == v.name) {
                            write_var(&mut out, v, &v.name, val, width);
                        }
                        // Auxiliary arrays are stored under their AUXILIARY names.
                        if v.name == "aux" && v.is_array() {
                            let own = b.vars.iter().filter(|(n, _)| self.spec.var(n).is_none());
                            own.for_each(|(n, val)| write_var(&mut out, v, n, val, width));
                        }
                    }
                }
                writeln!(out, "END {head}").unwrap();
            }
        }
        out
    }

    /// Write the file into `dir` (the simulation folder), with its child packages, and copy the
    /// data files it names (OPEN/CLOSE arrays and lists, files read as they are). Refused
    /// when a required variable is missing ([`Package::missing_required`]).
    pub fn write(&self, dir: &Path) -> Result<(), Error> {
        self.write_rows(dir, self.own_width())
    }

    /// [`Package::write`] with grid rows of `width` values, for packages of a model whose
    /// grid the caller knows.
    pub fn write_rows(&self, dir: &Path, width: usize) -> Result<(), Error> {
        self.check_required()?;
        let dest = dir.join(&self.fname);
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(&dest, self.render_rows(width))?;
        for b in &self.blocks {
            if let Some(e) = &b.external {
                copy(dir, &e.file)?;
            }
            for (_, v) in &b.vars {
                if let Value::Array(a) = v {
                    copy_array(dir, a)?;
                }
            }
        }
        for f in &self.files {
            copy(dir, f)?;
        }
        for c in &self.children {
            c.write_rows(dir, width)?;
        }
        Ok(())
    }
}

fn copy_array(dir: &Path, a: &Array) -> Result<(), Error> {
    match a {
        Array::External(e) => copy(dir, &e.file),
        Array::Layered(ls) => ls.iter().try_for_each(|l| copy_array(dir, l)),
        _ => Ok(()),
    }
}

/// Copy a data file to its place under `dir`, unless it is already there.
fn copy(dir: &Path, f: &ExtFile) -> Result<(), Error> {
    let Some(src) = &f.source else {
        return Ok(());
    };
    let dest = dir.join(&f.fname);
    let same = match (src.canonicalize(), dest.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if !same && src.is_file() {
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::copy(src, &dest)?;
    }
    Ok(())
}

/// Write one variable; `name` is the name written for arrays (the variable's own, or an
/// auxiliary variable's).
fn write_var(out: &mut String, v: &VarSpec, name: &str, val: &Value, width: usize) {
    let tag = v.name.to_ascii_uppercase();
    let scalar = matches!(v.kind.as_str(), "integer" | "double" | "string") && v.tagged;
    match val {
        Value::Flag(true) => writeln!(out, "  {tag}").unwrap(),
        Value::Flag(false) => {}
        Value::Int(i) if v.tagged => writeln!(out, "  {tag}  {i}").unwrap(),
        Value::Num(x) if v.tagged => writeln!(out, "  {tag}  {}", num(*x)).unwrap(),
        Value::Str(s) if v.tagged => writeln!(out, "  {tag}  {}", quote(s)).unwrap(),
        Value::Int(i) => writeln!(out, "  {i}").unwrap(),
        Value::Num(x) => writeln!(out, "  {}", num(*x)).unwrap(),
        Value::Str(s) => writeln!(out, "  {}", quote(s)).unwrap(),
        Value::Array(a) => {
            // A just-data array (time-array series) has no name line before its control record.
            if !v.just_data {
                let layered = if matches!(a, Array::Layered(_)) {
                    "  LAYERED"
                } else {
                    ""
                };
                writeln!(out, "  {name}{layered}").unwrap();
            }
            write_array_rows(out, a, width);
        }
        Value::Record(ts) if v.is_array() => writeln!(out, "  {name}  {}", row(ts)).unwrap(),
        Value::Record(ts) if scalar => writeln!(out, "  {tag}  {}", row(ts)).unwrap(),
        Value::Rows(rs) if scalar => rs
            .iter()
            .for_each(|r| writeln!(out, "  {tag}  {}", row(r)).unwrap()),
        Value::Record(ts) => writeln!(out, "  {}", row(ts)).unwrap(),
        Value::Rows(rs) => rs
            .iter()
            .for_each(|r| writeln!(out, "  {}", row(r)).unwrap()),
    }
}
