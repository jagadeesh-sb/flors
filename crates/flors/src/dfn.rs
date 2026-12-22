//! Parse MODFLOW 6 definition (.dfn) files: the same source FloPy generates its classes from.
use std::collections::HashMap;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/dfn_table.rs"));

/// One variable as declared in a definition file.
#[derive(Debug, Clone, Default)]
pub struct VarSpec {
    pub block: String,
    pub name: String,
    /// First word of `type`: keyword, integer, double, string, record, recarray, keystring.
    pub kind: String,
    /// Remaining words of `type`: member names for record, recarray and keystring.
    pub members: Vec<String>,
    pub shape: String,
    pub reader: String,
    pub optional: bool,
    pub tagged: bool,
    pub in_record: bool,
    pub layered: bool,
    pub block_variable: bool,
    pub removed: bool,
    pub default_value: Option<String>,
    pub valid: Vec<String>,
}

impl VarSpec {
    /// Grid arrays are read with `readarray`; everything else is a scalar, record or list.
    pub fn is_array(&self) -> bool {
        self.reader == "readarray"
    }
}

/// One component (package or name file), e.g. `gwf-chd` or `sim-nam`.
#[derive(Debug, Clone)]
pub struct Spec {
    pub component: String,
    /// Block names in file order, with their variables in file order.
    pub blocks: Vec<(String, Vec<VarSpec>)>,
    pub multi_package: bool,
    pub package_type: Option<String>,
}

impl Spec {
    pub fn var(&self, name: &str) -> Option<&VarSpec> {
        let n = name.to_ascii_lowercase();
        self.blocks
            .iter()
            .flat_map(|(_, v)| v)
            .find(|v| v.name == n)
    }

    /// Variables written directly in a block (not members of a record).
    pub fn top_level<'a>(&'a self, block: &'a str) -> impl Iterator<Item = &'a VarSpec> + 'a {
        self.blocks
            .iter()
            .filter(move |(b, _)| b == block)
            .flat_map(|(_, v)| v)
            .filter(|v| !v.in_record && !v.block_variable && !v.removed)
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
