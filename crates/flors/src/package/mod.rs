//! One MODFLOW 6 input file, validated against its definition file and written in block order.
mod access;
mod data;
mod defaults;
mod error;
mod keyed;
mod required;
mod write;

pub use data::PeriodRows;

use crate::dfn::{self, Spec, VarSpec};
use crate::value::{Array, ExtFile, Tok, Value};
pub use error::Error;

/// A block whose data sit in their own file (`OPEN/CLOSE` on the first line of the block).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtList {
    /// The data file.
    pub file: ExtFile,
    /// Words after the file name, e.g. `(BINARY)`.
    pub options: Vec<Tok>,
}

/// Stored data of one block instance, e.g. `period 1`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BlockData {
    pub(crate) name: String,
    /// Words after the block name on the BEGIN line: period number, `FILEOUT x.csv`, ...
    pub(crate) header: Vec<Tok>,
    pub(crate) vars: Vec<(String, Value)>,
    pub(crate) external: Option<ExtList>,
}

impl BlockData {
    fn index(&self) -> Option<usize> {
        match self.header.as_slice() {
            [Tok::Int(i)] if *i >= 0 => Some(*i as usize),
            _ => None,
        }
    }
}

/// One input file: its definition, file name, block data and the files it names.
#[derive(Debug, Clone)]
pub struct Package {
    /// The definition file this package follows.
    pub spec: &'static Spec,
    /// File name written in the model or simulation name file.
    pub fname: String,
    /// Optional package name (third column in the name file).
    pub pname: Option<String>,
    blocks: Vec<BlockData>,
    /// Packages this one names with FILEIN (time series, observations, ...), written with it.
    pub children: Vec<Package>,
    /// Files this package reads that flors does not parse, copied when the package is written.
    pub files: Vec<ExtFile>,
}

// The definition is a shared static, so packages compare by component name and content. An
// empty options block means nothing to MODFLOW 6 and the writer always adds one, so it is not
// content either.
impl PartialEq for Package {
    fn eq(&self, o: &Self) -> bool {
        let content = |p: &Package| -> Vec<BlockData> {
            let empty = |b: &BlockData| b.name == "options" && b.vars.is_empty();
            p.blocks.iter().filter(|b| !empty(b)).cloned().collect()
        };
        self.spec.component == o.spec.component
            && self.fname == o.fname
            && self.pname == o.pname
            && content(self) == content(o)
            && self.children == o.children
            && self.files == o.files
    }
}

/// True when every value of `a` is stored as a whole number.
fn whole(a: &Array) -> bool {
    match a {
        Array::Const(_) | Array::Values(_) => false,
        Array::ConstInt(_) | Array::Ints(_) => true,
        Array::Layered(ls) => ls.iter().all(whole),
        Array::External(e) => whole(&e.data),
    }
}

/// False when a number in `val` is NaN or infinite: the writer would put `NaN` or `inf` in
/// the file, which the loader does not read back.
fn finite(val: &Value) -> bool {
    fn arr(a: &Array) -> bool {
        match a {
            Array::Const(x) => x.is_finite(),
            Array::Values(vs) => vs.iter().all(|x| x.is_finite()),
            Array::Layered(ls) => ls.iter().all(arr),
            Array::External(e) => arr(&e.data),
            Array::ConstInt(_) | Array::Ints(_) => true,
        }
    }
    let toks = |ts: &[Tok]| {
        ts.iter()
            .all(|t| !matches!(t, Tok::Num(x) if !x.is_finite()))
    };
    match val {
        Value::Num(x) => x.is_finite(),
        Value::Array(a) => arr(a),
        Value::Record(ts) => toks(ts),
        Value::Rows(rs) => rs.iter().all(|r| toks(r)),
        Value::Flag(_) | Value::Int(_) | Value::Str(_) => true,
    }
}

fn fits(v: &VarSpec, val: &Value) -> bool {
    match (v.kind.as_str(), val) {
        ("integer", Value::Array(a)) => v.is_array() && whole(a),
        (_, Value::Array(_)) => v.is_array(),
        // TIMEARRAYSERIES and NETCDF stand in place of array data.
        (_, Value::Record(_)) if v.is_array() => true,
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
            children: Vec::new(),
            files: Vec::new(),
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
        if !finite(val) {
            return Err(Error::WrongKind {
                component,
                name: name.into(),
                kind: format!("{} that must be finite", v.kind),
            });
        }
        Ok(v)
    }

    fn put(&mut self, block: &str, header: Vec<Tok>, name: &str, val: Value) {
        let i = match self
            .blocks
            .iter()
            .position(|b| b.name == block && b.header == header)
        {
            Some(i) => i,
            None => self.begin_block(block, header),
        };
        let b = &mut self.blocks[i];
        // Data set in memory replace an OPEN/CLOSE file, which would otherwise win on write.
        b.external = None;
        match b.vars.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = val,
            None => b.vars.push((name.into(), val)),
        }
    }

    /// Refuse a setter that does not suit `v`'s block: MODFLOW 6 stops on `BEGIN period`
    /// with no number, and reads nothing from `BEGIN dimensions 3`.
    fn check_block(&self, v: &VarSpec, numbered_call: bool) -> Result<(), Error> {
        let hint = match (self.spec.block_variable(&v.block), numbered_call) {
            (Some(b), false) if b.kind == "integer" => "use set_in with its number",
            (Some(b), _) if b.kind != "integer" => "use set_at with its BEGIN line words",
            (None, true) => "use set, as the block takes no number",
            _ => return Ok(()),
        };
        Err(Error::WrongBlock {
            component: self.spec.component.clone(),
            name: v.name.clone(),
            block: v.block.clone(),
            hint,
        })
    }

    /// Set a variable of a non-indexed block (options, dimensions, griddata, ...).
    pub fn set(&mut self, name: &str, val: impl Into<Value>) -> Result<&mut Self, Error> {
        let val = val.into();
        let v = self.check(name, &val)?;
        self.check_block(v, false)?;
        let block = v.block.clone();
        self.put(&block, Vec::new(), &v.name.clone(), val);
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
        self.check_block(v, true)?;
        let block = v.block.clone();
        self.put(&block, vec![Tok::from(index)], &v.name.clone(), val);
        Ok(self)
    }

    fn find(&self, index: Option<usize>, name: &str) -> Option<&Value> {
        let n = name.to_ascii_lowercase();
        self.blocks
            .iter()
            .filter(|b| b.index() == index)
            .find_map(|b| b.vars.iter().find(|(k, _)| *k == n).map(|(_, v)| v))
    }

    /// The value of a variable in a block without an index (options, dimensions, griddata).
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.find(None, name)
    }

    /// The value of a variable in indexed block `index` (stress period, solution group).
    pub fn get_in(&self, index: usize, name: &str) -> Option<&Value> {
        self.find(Some(index), name)
    }

    /// An array as `n` numbers, constants repeated and FACTOR applied (FloPy's `get_data`).
    pub fn get_array(&self, name: &str, n: usize) -> Option<Vec<f64>> {
        match self.get(name)? {
            Value::Array(a) => Some(a.values(n)),
            _ => None,
        }
    }

    /// An array of indexed block `index` as `n` numbers, e.g. recharge of one period.
    pub fn get_array_in(&self, index: usize, name: &str, n: usize) -> Option<Vec<f64>> {
        match self.get_in(index, name)? {
            Value::Array(a) => Some(a.values(n)),
            _ => None,
        }
    }

    /// Rows of a list or repeated record; a single record is one row.
    pub fn get_rows(&self, name: &str) -> Option<Vec<Vec<Tok>>> {
        rows_of(self.get(name)?)
    }

    /// Rows of a list in indexed block `index`, e.g. the wells of one stress period.
    pub fn get_rows_in(&self, index: usize, name: &str) -> Option<Vec<Vec<Tok>>> {
        rows_of(self.get_in(index, name)?)
    }

    /// Every block instance in file order: name, words after the name on its BEGIN line, and
    /// its variables.
    pub fn blocks(&self) -> impl Iterator<Item = (&str, &[Tok], &[(String, Value)])> {
        self.blocks
            .iter()
            .map(|b| (b.name.as_str(), b.header.as_slice(), b.vars.as_slice()))
    }

    /// The indices given for `block`, e.g. the stress periods that have a period block.
    pub fn indices(&self, block: &str) -> Vec<usize> {
        let b = block.to_ascii_lowercase();
        self.blocks
            .iter()
            .filter(|d| d.name == b)
            .filter_map(BlockData::index)
            .collect()
    }

    /// The OPEN/CLOSE file of indexed block `index`, when its data are kept outside.
    pub fn external_in(&self, index: usize) -> Option<&ExtList> {
        self.blocks
            .iter()
            .find(|b| b.index() == Some(index))?
            .external
            .as_ref()
    }

    pub(crate) fn begin_block(&mut self, name: &str, header: Vec<Tok>) -> usize {
        self.blocks.push(BlockData {
            name: name.into(),
            header,
            vars: Vec::new(),
            external: None,
        });
        self.blocks.len() - 1
    }

    /// Store a value read from a file; a name seen again in the same block adds a row, as
    /// MODFLOW 6 does for repeated records such as `SAVE HEAD` lines or several `TS6` files.
    pub(crate) fn add_loaded(&mut self, blk: usize, name: &str, val: Value) {
        let vars = &mut self.blocks[blk].vars;
        let Some(slot) = vars.iter_mut().find(|(n, _)| n == name) else {
            vars.push((name.into(), val));
            return;
        };
        let old = std::mem::replace(&mut slot.1, Value::Flag(true));
        slot.1 = match (old, val) {
            (Value::Flag(f), _) => Value::Flag(f),
            (Value::Record(a), Value::Record(b)) => Value::Rows(vec![a, b]),
            (Value::Rows(mut a), Value::Record(b)) => {
                a.push(b);
                Value::Rows(a)
            }
            (Value::Rows(mut a), Value::Rows(b)) => {
                a.extend(b);
                Value::Rows(a)
            }
            (_, new) => new,
        };
    }

    pub(crate) fn set_external(&mut self, blk: usize, ext: ExtList) {
        self.blocks[blk].external = Some(ext);
    }

    /// Drop the blocks `keep` refuses; name files are rebuilt from the simulation's parts.
    pub(crate) fn retain_blocks(&mut self, keep: impl Fn(&str) -> bool) {
        self.blocks.retain(|b| keep(&b.name));
    }
}

fn rows_of(v: &Value) -> Option<Vec<Vec<Tok>>> {
    match v {
        Value::Rows(r) => Some(r.clone()),
        Value::Record(r) => Some(vec![r.clone()]),
        _ => None,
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
