//! Parse MODFLOW 6 definition (.dfn) files: the same source FloPy generates its classes from.
use std::collections::HashMap;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/dfn_table.rs"));

/// One variable as declared in a definition file.
#[derive(Debug, Clone, Default)]
pub struct VarSpec {
    /// Block the variable is read in, e.g. `options`.
    pub block: String,
    /// Lower-case variable name.
    pub name: String,
    /// First word of `type`: keyword, integer, double, string, record, recarray, keystring.
    pub kind: String,
    /// Remaining words of `type`: member names for record, recarray and keystring.
    pub members: Vec<String>,
    /// Dimensions, e.g. `(ncelldim)` or `(naux)`; empty for a scalar.
    pub shape: String,
    /// `urword` for words on a line, `readarray` for grid arrays.
    pub reader: String,
    /// May be left out of the file.
    pub optional: bool,
    /// Written after its own keyword, e.g. `NLAY 3`.
    pub tagged: bool,
    /// Part of a record, recarray or keystring, never set alone.
    pub in_record: bool,
    /// May be given one layer at a time.
    pub layered: bool,
    /// Read from the BEGIN line, e.g. the period number.
    pub block_variable: bool,
    /// Taken out of MODFLOW 6.
    pub removed: bool,
    /// Value MODFLOW 6 uses when it is left out.
    pub default_value: Option<String>,
    /// Allowed words, when limited.
    pub valid: Vec<String>,
    /// Other spellings MODFLOW 6 accepts for this keyword, e.g. `name` for `names`.
    pub other_names: Vec<String>,
    /// A time-series name may stand in place of the number.
    pub time_series: bool,
    /// The block holds only this array's data, with no variable name line (time-array series).
    pub just_data: bool,
}

impl VarSpec {
    /// Grid arrays are read with `readarray`; everything else is a scalar, record or list.
    pub fn is_array(&self) -> bool {
        self.reader == "readarray"
    }

    /// True when `word` is this variable's keyword, in any case or accepted spelling.
    pub fn is_called(&self, word: &str) -> bool {
        let w = word.to_ascii_lowercase();
        self.name == w || self.other_names.contains(&w)
    }
}

/// One component (package or name file), e.g. `gwf-chd` or `sim-nam`.
#[derive(Debug, Clone)]
pub struct Spec {
    /// Component name, e.g. `gwf-chd`.
    pub component: String,
    /// Block names in file order, with their variables in file order.
    pub blocks: Vec<(String, Vec<VarSpec>)>,
    /// A model may hold several packages of this type.
    pub multi_package: bool,
    /// FloPy's package grouping, e.g. `stress-package`.
    pub package_type: Option<String>,
}

impl Spec {
    /// A variable by name, searching every block.
    pub fn var(&self, name: &str) -> Option<&VarSpec> {
        let n = name.to_ascii_lowercase();
        self.blocks
            .iter()
            .flat_map(|(_, v)| v)
            .find(|v| v.name == n)
    }

    /// A variable by name, preferring `block`: record members share names across blocks.
    pub fn member(&self, block: &str, name: &str) -> Option<&VarSpec> {
        let n = name.to_ascii_lowercase();
        self.blocks
            .iter()
            .filter(|(b, _)| b == block)
            .flat_map(|(_, v)| v)
            .find(|v| v.name == n)
            .or_else(|| self.var(&n))
    }

    /// Variables written directly in a block (not members of a record).
    pub fn top_level<'a>(&'a self, block: &str) -> impl Iterator<Item = &'a VarSpec> + 'a {
        let block = block.to_string();
        self.blocks
            .iter()
            .filter(move |(b, _)| *b == block)
            .flat_map(|(_, v)| v)
            .filter(|v| !v.in_record && !v.block_variable && !v.removed)
    }

    /// The variable `block` reads from its BEGIN line (period number, TAS time, OBS output
    /// file), when it has one.
    pub fn block_variable(&self, block: &str) -> Option<&VarSpec> {
        let (_, vars) = self.blocks.iter().find(|(b, _)| b == block)?;
        vars.iter().find(|v| v.block_variable)
    }

    /// True when `block` is numbered on its BEGIN line, e.g. `period 2`, `solutiongroup 1`.
    pub fn is_numbered(&self, block: &str) -> bool {
        self.block_variable(block)
            .is_some_and(|v| v.kind == "integer")
    }

    /// The option keyword that turns a list package into its array form, when this is one:
    /// `readasarrays` for rcha/evta, `readarraygrid` for chdg/drng/ghbg/rivg/welg.
    pub fn array_switch(&self) -> Option<&'static str> {
        let short = self.component.split('-').nth(1)?;
        ["readasarrays", "readarraygrid"].into_iter().find(|k| {
            self.var(k).is_some_and(|v| v.kind == "keyword")
                && (short.ends_with('a') || short.ends_with('g'))
        })
    }

    /// File-type token used in name files, e.g. `CHD6` for `gwf-chd`. Array forms share the
    /// list package's token (`RCH6` for `gwf-rcha`); MODFLOW tells them apart by the option.
    pub fn ftype(&self) -> String {
        let mut short = self
            .component
            .split('-')
            .nth(1)
            .unwrap_or(&self.component)
            .to_string();
        if self.array_switch().is_some() {
            short.pop();
        }
        format!("{}6", short.to_ascii_uppercase())
    }
}

fn truthy(v: &str) -> bool {
    v.trim().eq_ignore_ascii_case("true")
}

/// Parse the text of one definition file.
pub fn parse(component: &str, text: &str) -> Spec {
    let mut spec = Spec {
        component: component.to_string(),
        blocks: Vec::new(),
        multi_package: false,
        package_type: None,
    };
    let mut cur: Option<VarSpec> = None;
    // Entries without a block (common.dfn) are shared description text, not input.
    let push = |v: VarSpec, spec: &mut Spec| {
        if v.block.is_empty() {
            return;
        }
        match spec.blocks.iter_mut().find(|(b, _)| *b == v.block) {
            Some((_, vars)) => vars.push(v),
            None => spec.blocks.push((v.block.clone(), vec![v])),
        }
    };
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(c) = line.strip_prefix('#') {
            let c = c.trim();
            if c.starts_with("flopy multi-package") {
                spec.multi_package = true;
            } else if let Some(t) = c.strip_prefix("package-type") {
                spec.package_type = Some(t.trim().to_string());
            }
            continue;
        }
        if line.is_empty() {
            if let Some(v) = cur.take() {
                push(v, &mut spec);
            }
            continue;
        }
        let (key, val) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let val = val.trim();
        let v = cur.get_or_insert_with(|| VarSpec {
            tagged: true,
            ..Default::default()
        });
        match key {
            "block" => v.block = val.to_string(),
            "name" => v.name = val.to_ascii_lowercase(),
            "type" => {
                let mut it = val.split_whitespace();
                v.kind = it.next().unwrap_or("").to_string();
                v.members = it.map(|s| s.to_ascii_lowercase()).collect();
            }
            "shape" => v.shape = val.to_string(),
            "reader" => v.reader = val.to_string(),
            "optional" => v.optional = truthy(val),
            "tagged" => v.tagged = truthy(val),
            "in_record" => v.in_record = truthy(val),
            "layered" => v.layered = truthy(val),
            "block_variable" => v.block_variable = truthy(val),
            "removed" => v.removed = !val.is_empty(),
            "default_value" => v.default_value = Some(val.to_string()),
            "valid" => v.valid = val.split_whitespace().map(str::to_string).collect(),
            "other_names" => {
                v.other_names = val
                    .split_whitespace()
                    .map(|s| s.to_ascii_lowercase())
                    .collect()
            }
            "time_series" => v.time_series = truthy(val),
            "just_data" => v.just_data = truthy(val),
            _ => {}
        }
    }
    if let Some(v) = cur.take() {
        push(v, &mut spec);
    }
    spec
}

/// All 130 embedded definition files, parsed once.
pub fn specs() -> &'static HashMap<String, Spec> {
    static SPECS: OnceLock<HashMap<String, Spec>> = OnceLock::new();
    SPECS.get_or_init(|| {
        DFN_FILES
            .iter()
            .map(|(n, t)| (n.to_string(), parse(n, t)))
            .collect()
    })
}

/// Look up one component, e.g. `spec("gwf-chd")`.
pub fn spec(component: &str) -> Option<&'static Spec> {
    specs().get(&component.to_ascii_lowercase())
}
