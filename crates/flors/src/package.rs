//! One MODFLOW 6 input file, validated against its definition file and written in block order.
use crate::dfn::{self, Spec, VarSpec};
use crate::value::{num, row, write_array_body, Array, Value};
use std::fmt::Write;

#[derive(Debug)]
pub enum Error {
    UnknownComponent(String),
    UnknownVariable {
        component: String,
        name: String,
        valid: Vec<String>,
    },
    RecordMember {
        component: String,
        name: String,
    },
    WrongKind {
        component: String,
        name: String,
        kind: String,
    },
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::UnknownComponent(c) => write!(f, "no MODFLOW 6 component called '{c}'"),
            Error::UnknownVariable {
                component,
                name,
                valid,
            } => {
                write!(
                    f,
                    "'{name}' is not a variable of {component}; valid: {}",
                    valid.join(", ")
                )
            }
            Error::RecordMember { component, name } => {
                write!(
                    f,
                    "'{name}' is part of a record in {component}; set the record instead"
                )
            }
            Error::WrongKind {
                component,
                name,
                kind,
            } => {
                write!(
                    f,
                    "'{name}' in {component} is a {kind}; the value given does not fit"
                )
            }
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// Stored data of one block instance, e.g. `period 1`.
#[derive(Debug, Clone)]
struct BlockData {
    name: String,
    index: Option<usize>,
    vars: Vec<(String, Value)>,
}

#[derive(Debug, Clone)]
pub struct Package {
    pub spec: &'static Spec,
    /// File name written in the model or simulation name file.
    pub fname: String,
    /// Optional package name (third column in the name file).
    pub pname: Option<String>,
    blocks: Vec<BlockData>,
}

fn fits(v: &VarSpec, val: &Value) -> bool {
    match (v.kind.as_str(), val) {
        (_, Value::Array(_)) => v.is_array(),
        ("keyword", Value::Flag(_)) => true,
        ("integer", Value::Int(_)) => !v.is_array(),
        ("double", Value::Num(_) | Value::Int(_)) => !v.is_array(),
        ("string", Value::Str(_)) => true,
        ("record" | "keystring", Value::Record(_) | Value::Rows(_)) => true,
        ("recarray", Value::Rows(_)) => true,
        ("string", Value::Rows(_) | Value::Record(_)) => true,
        _ => false,
    }
}

impl Package {
    /// A new, empty package, e.g. `Package::new("gwf-chd", "m.chd")`.
    pub fn new(component: &str, fname: &str) -> Result<Self, Error> {
        let spec = dfn::spec(component).ok_or_else(|| Error::UnknownComponent(component.into()))?;
        Ok(Package {
            spec,
            fname: fname.into(),
            pname: None,
            blocks: Vec::new(),
        })
    }

    fn check(&self, name: &str, val: &Value) -> Result<&'static VarSpec, Error> {
        let component = self.spec.component.clone();
        let v = self.spec.var(name).ok_or_else(|| Error::UnknownVariable {
            component: component.clone(),
            name: name.into(),
            valid: self
                .spec
                .blocks
                .iter()
                .flat_map(|(_, v)| v)
                .filter(|v| !v.in_record && !v.block_variable)
                .map(|v| v.name.clone())
                .collect(),
        })?;
        if v.in_record || v.block_variable {
            return Err(Error::RecordMember {
                component,
                name: name.into(),
            });
        }
        if !fits(v, val) {
            return Err(Error::WrongKind {
                component,
                name: name.into(),
                kind: v.kind.clone(),
            });
        }
        Ok(v)
    }

    fn put(&mut self, block: &str, index: Option<usize>, name: &str, val: Value) {
        let b = match self
            .blocks
            .iter_mut()
            .position(|b| b.name == block && b.index == index)
        {
            Some(i) => &mut self.blocks[i],
            None => {
                self.blocks.push(BlockData {
                    name: block.into(),
                    index,
                    vars: Vec::new(),
                });
                self.blocks.last_mut().unwrap()
            }
        };
        match b.vars.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = val,
            None => b.vars.push((name.into(), val)),
        }
    }

    /// Set a variable of a non-indexed block (options, dimensions, griddata, ...).
    pub fn set(&mut self, name: &str, val: impl Into<Value>) -> Result<&mut Self, Error> {
        let val = val.into();
        let v = self.check(name, &val)?;
        let block = v.block.clone();
        self.put(&block, None, &v.name.clone(), val);
        Ok(self)
    }

    /// Set a variable of an indexed block, e.g. stress period `kper` (one-based, as in MODFLOW).
    pub fn set_in(
        &mut self,
        index: usize,
        name: &str,
        val: impl Into<Value>,
    ) -> Result<&mut Self, Error> {
        let val = val.into();
        let v = self.check(name, &val)?;
        let block = v.block.clone();
        self.put(&block, Some(index), &v.name.clone(), val);
        Ok(self)
    }

    /// Largest list length over all period blocks: what MAXBOUND must be at least.
    fn max_rows(&self) -> usize {
        self.blocks
            .iter()
            .filter(|b| b.index.is_some())
            .flat_map(|b| b.vars.iter())
            .map(|(_, v)| if let Value::Rows(r) = v { r.len() } else { 0 })
            .max()
            .unwrap_or(0)
    }

    /// The full text of the input file.
    pub fn render(&self) -> String {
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
                index: None,
                vars: vec![("maxbound".into(), Value::Int(n))],
            });
        }
        // An array-form package is only read as arrays when its option keyword is present.
        if let Some(k) = self.spec.array_switch() {
            match blocks.iter_mut().find(|b| b.name == "options") {
                Some(b) if b.vars.iter().any(|(n, _)| n == k) => {}
                Some(b) => b.vars.push((k.into(), Value::Flag(true))),
                None => blocks.push(BlockData {
                    name: "options".into(),
                    index: None,
                    vars: vec![(k.into(), Value::Flag(true))],
                }),
            }
        }
        for (bname, _) in &self.spec.blocks {
            let mut inst: Vec<&BlockData> = blocks.iter().filter(|b| &b.name == bname).collect();
            inst.sort_by_key(|b| b.index);
            // Options blocks are written even when empty, as MODFLOW expects them first.
            if inst.is_empty() && bname == "options" {
                out.push_str("\nBEGIN options\nEND options\n");
            }
            for b in inst {
                let head = match b.index {
                    Some(i) => format!("{bname}  {i}"),
                    None => bname.clone(),
                };
                writeln!(out, "\nBEGIN {head}").unwrap();
                for v in self.spec.top_level(bname) {
                    if let Some((_, val)) = b.vars.iter().find(|(n, _)| *n == v.name) {
                        write_var(&mut out, v, val);
                    }
                }
                writeln!(out, "END {head}").unwrap();
            }
        }
        out
    }

    pub fn write(&self, dir: &std::path::Path) -> Result<(), Error> {
        std::fs::write(dir.join(&self.fname), self.render())?;
        Ok(())
    }
}

fn write_var(out: &mut String, v: &VarSpec, val: &Value) {
    let tag = v.name.to_ascii_uppercase();
    match val {
        Value::Flag(true) => writeln!(out, "  {tag}").unwrap(),
        Value::Flag(false) => {}
        Value::Int(i) if v.tagged => writeln!(out, "  {tag}  {i}").unwrap(),
        Value::Num(x) if v.tagged => writeln!(out, "  {tag}  {}", num(*x)).unwrap(),
        Value::Str(s) if v.tagged => writeln!(out, "  {tag}  {s}").unwrap(),
        Value::Int(i) => writeln!(out, "  {i}").unwrap(),
        Value::Num(x) => writeln!(out, "  {}", num(*x)).unwrap(),
        Value::Str(s) => writeln!(out, "  {s}").unwrap(),
        Value::Array(a) => {
            let layered = matches!(a, Array::Layered(_));
            writeln!(
                out,
                "  {}{}",
                v.name,
                if layered { "  LAYERED" } else { "" }
            )
            .unwrap();
            write_array_body(out, a);
        }
        Value::Record(ts) => writeln!(out, "  {}", row(ts)).unwrap(),
        Value::Rows(rs) => rs
            .iter()
            .for_each(|r| writeln!(out, "  {}", row(r)).unwrap()),
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Flag(v)
    }
}
impl From<i64> for Value {
    fn from(v: i64) -> Self {
        Value::Int(v)
    }
}
impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Num(v)
    }
}
impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Str(v.into())
    }
}
impl From<Array> for Value {
    fn from(v: Array) -> Self {
        Value::Array(v)
    }
}
