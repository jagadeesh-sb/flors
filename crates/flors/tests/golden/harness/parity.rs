//! Input value parity: the numbers flors loads from FloPy's written input against the
//! numbers it loads from the original input.
//!
//! FloPy writes reals with 8 decimals, fixed (`{:15.8f}`) or scientific (`{:.8E}`)
//! (pm/parity.md). A value agrees when its bits are equal (exact) or when FloPy's value is
//! the original printed in one of those two forms and read back (rounded). Anything else is
//! a mismatch. Variables, blocks or packages on one side only, and changed words, hold no
//! number to compare but are still lost input: [`verdict`] fails on them.
use flors::{Array, Package, Simulation, Tok, Value};

/// Agreement counts for one or more simulations.
#[derive(Debug, Clone, Default)]
pub struct Parity {
    /// Numbers with equal bits.
    pub exact: usize,
    /// Numbers equal to the original after FloPy's 8-decimal rounding.
    pub rounded: usize,
    /// Numbers that differ by more than the rounding.
    pub mismatched: usize,
    /// Words (names, keywords, file names) that differ, case ignored.
    pub words_differ: usize,
    /// Packages, blocks or variables present on one side only, or shaped differently.
    pub unpaired: usize,
    /// Every unpaired item, so known ones can be told from new ones.
    pub unpaired_items: Vec<String>,
    /// The first few differences, for the report.
    pub notes: Vec<String>,
}

impl Parity {
    /// Add another simulation's counts.
    pub fn merge(&mut self, o: &Parity) {
        self.exact += o.exact;
        self.rounded += o.rounded;
        self.mismatched += o.mismatched;
        self.words_differ += o.words_differ;
        self.unpaired += o.unpaired;
        self.unpaired_items.extend(o.unpaired_items.iter().cloned());
        for n in &o.notes {
            self.note(n.clone());
        }
    }

    fn note(&mut self, n: String) {
        if self.notes.len() < 8 {
            self.notes.push(n);
        }
    }

    fn number(&mut self, a: f64, b: f64, at: &dyn Fn() -> String) {
        if a.to_bits() == b.to_bits() {
            self.exact += 1;
        } else if rounded(a, b) {
            self.rounded += 1;
        } else {
            self.mismatched += 1;
            self.note(format!("{}: {a:e} became {b:e}", at()));
        }
    }

    fn unpaired(&mut self, what: String) {
        self.unpaired += 1;
        self.unpaired_items.push(what.clone());
        self.note(what);
    }
}

/// Unpaired items that change no run: `ex-gwe-geotherm` has OC period blocks 51 and 100 with
/// NPER 50, and FloPy does not write period 100 (51 is empty). MODFLOW 6 never reaches them.
pub const KNOWN_UNPAIRED: &[(&str, &str)] = &[(
    "ex-gwe-geotherm",
    "gwe-geotherm.oc: block period [Int(100)] not in FloPy's input",
)];

/// Problems and notes for the input parity of example `ex`. `p` is None when FloPy's input
/// is not in the cache: nothing was compared, so that fails unless `allow_skip`.
pub fn verdict(ex: &str, p: Option<&Parity>, allow_skip: bool) -> (Vec<String>, Vec<String>) {
    let (mut problems, mut notes) = (Vec::new(), Vec::new());
    let Some(p) = p else {
        let why = "FloPy's input is not in the cache: input parity not checked \
                   (run python scripts/golden.py, or set FLORS_ALLOW_SKIP=1)";
        match allow_skip {
            true => notes.push(why.into()),
            false => problems.push(why.into()),
        }
        return (problems, notes);
    };
    if p.mismatched > 0 {
        problems.push(format!(
            "{} input numbers differ beyond FloPy's rounding: {:?}",
            p.mismatched, p.notes
        ));
    }
    if p.words_differ > 0 {
        problems.push(format!(
            "{} input words differ: {:?}",
            p.words_differ, p.notes
        ));
    }
    let known = |i: &String| KNOWN_UNPAIRED.contains(&(ex, i.as_str()));
    let (old, new): (Vec<_>, Vec<_>) = p.unpaired_items.iter().partition(|i| known(i));
    if !new.is_empty() {
        problems.push(format!("{} input items unpaired: {new:?}", new.len()));
    }
    if !old.is_empty() {
        notes.push(format!("{} known input items unpaired: {old:?}", old.len()));
    }
    (problems, notes)
}

/// `b` is `a` printed with 8 decimals, fixed or scientific, and read back.
pub fn rounded(a: f64, b: f64) -> bool {
    let fixed: Option<f64> = format!("{a:.8}").parse().ok();
    let sci: Option<f64> = format!("{a:.8e}").parse().ok();
    fixed == Some(b) || sci == Some(b)
}

/// Cells of a model, from its discretisation package; constants in its arrays stand for
/// this many values.
fn cells(m: &flors::Model) -> Option<usize> {
    let dis = m
        .packages
        .iter()
        .find(|p| p.spec.component.contains("-dis"))?;
    let int = |k: &str| match dis.get(k) {
        Some(Value::Int(i)) => usize::try_from(*i).ok(),
        _ => None,
    };
    int("nodes").or_else(|| {
        Some(
            int("nlay").unwrap_or(1)
                * int("ncpl").or(int("nrow").zip(int("ncol")).map(|(r, c)| r * c))?,
        )
    })
}

/// Every package with the cell count of the model it belongs to (None outside models).
fn with_cells(sim: &Simulation) -> Vec<(&Package, Option<usize>)> {
    fn walk<'a>(p: &'a Package, n: Option<usize>, out: &mut Vec<(&'a Package, Option<usize>)>) {
        out.push((p, n));
        p.children.iter().for_each(|c| walk(c, n, out));
    }
    let mut out = Vec::new();
    walk(&sim.options, None, &mut out);
    walk(&sim.tdis, None, &mut out);
    sim.solutions
        .iter()
        .for_each(|(s, _)| walk(s, None, &mut out));
    for m in &sim.models {
        let n = cells(m);
        walk(&m.options, n, &mut out);
        m.packages.iter().for_each(|p| walk(p, n, &mut out));
    }
    sim.exchanges
        .iter()
        .for_each(|e| walk(&e.package, None, &mut out));
    out
}

/// Compare every package of `orig` with the package of the same type and file in `flopy`.
pub fn compare(orig: &Simulation, flopy: &Simulation) -> Parity {
    let mut p = Parity::default();
    let key = |q: &Package| (q.spec.component.clone(), q.fname.to_ascii_lowercase());
    let (mine, theirs) = (with_cells(orig), with_cells(flopy));
    for (a, n) in &mine {
        match theirs.iter().find(|(b, _)| key(b) == key(a)) {
            Some((b, _)) => package(a, b, *n, &mut p),
            None => p.unpaired(format!(
                "{} {}: not in FloPy's input",
                a.spec.component, a.fname
            )),
        }
    }
    for (b, _) in &theirs {
        if !mine.iter().any(|(a, _)| key(a) == key(b)) {
            p.unpaired(format!(
                "{} {}: only in FloPy's input",
                b.spec.component, b.fname
            ));
        }
    }
    p
}

fn package(a: &Package, b: &Package, cells: Option<usize>, p: &mut Parity) {
    let theirs: Vec<_> = b.blocks().collect();
    for (name, head, vars) in a.blocks() {
        let Some((_, _, bvars)) = theirs.iter().find(|(n, h, _)| *n == name && *h == head) else {
            if !vars.is_empty() {
                p.unpaired(format!(
                    "{}: block {name} {head:?} not in FloPy's input",
                    a.fname
                ));
            }
            continue;
        };
        for (vname, va) in vars {
            let at = || format!("{} {name} {vname}", a.fname);
            match bvars.iter().find(|(n, _)| n == vname) {
                Some((_, vb)) => value(va, vb, cells, p, &at),
                None => p.unpaired(format!("{}: not written by FloPy", at())),
            }
        }
        for (vname, _) in bvars
            .iter()
            .filter(|(n, _)| !vars.iter().any(|(m, _)| m == n))
        {
            p.unpaired(format!("{} {name} {vname}: added by FloPy", a.fname));
        }
    }
}

fn value(a: &Value, b: &Value, cells: Option<usize>, p: &mut Parity, at: &dyn Fn() -> String) {
    match (a, b) {
        (Value::Flag(x), Value::Flag(y)) if x == y => p.exact += 1,
        (Value::Int(x), Value::Int(y)) => p.number(*x as f64, *y as f64, at),
        (Value::Num(x), Value::Num(y)) => p.number(*x, *y, at),
        (Value::Int(x), Value::Num(y)) => p.number(*x as f64, *y, at),
        (Value::Num(x), Value::Int(y)) => p.number(*x, *y as f64, at),
        (Value::Str(x), Value::Str(y)) => word(x, y, p, at),
        (Value::Array(x), Value::Array(y)) => array(x, y, cells, p, at),
        (Value::Record(x), Value::Record(y)) => row(x, y, p, at),
        (Value::Rows(x), Value::Rows(y)) if x.len() == y.len() => {
            x.iter().zip(y).for_each(|(r, s)| row(r, s, p, at));
        }
        _ => p.unpaired(format!("{}: {} became {}", at(), kind(a), kind(b))),
    }
}

fn kind(v: &Value) -> String {
    match v {
        Value::Rows(r) => format!("{} rows", r.len()),
        other => format!("{other:?}").chars().take(40).collect(),
    }
}

fn word(x: &str, y: &str, p: &mut Parity, at: &dyn Fn() -> String) {
    if x.eq_ignore_ascii_case(y) {
        return;
    }
    // A word that is a number on both sides (a time-series slot holding a value) is a number.
    match (x.parse::<f64>(), y.parse::<f64>()) {
        (Ok(a), Ok(b)) => p.number(a, b, at),
        _ => {
            p.words_differ += 1;
            p.note(format!("{}: '{x}' became '{y}'", at()));
        }
    }
}

fn row(x: &[Tok], y: &[Tok], p: &mut Parity, at: &dyn Fn() -> String) {
    if x.len() != y.len() {
        p.unpaired(format!(
            "{}: a row of {} tokens became {}",
            at(),
            x.len(),
            y.len()
        ));
        return;
    }
    for (s, t) in x.iter().zip(y) {
        match (s, t) {
            (Tok::Str(a), Tok::Str(b)) => word(a, b, p, at),
            (Tok::Cell(a), Tok::Cell(b)) if a.len() == b.len() => {
                a.iter()
                    .zip(b)
                    .for_each(|(i, j)| p.number(*i as f64, *j as f64, at));
            }
            _ => match (s.as_f64(), t.as_f64()) {
                (Some(a), Some(b)) => p.number(a, b, at),
                _ => p.unpaired(format!("{}: token {s:?} became {t:?}", at())),
            },
        }
    }
}

fn len(a: &Array) -> Option<usize> {
    match a {
        Array::Const(_) | Array::ConstInt(_) => None,
        Array::Values(v) => Some(v.len()),
        Array::Ints(v) => Some(v.len()),
        Array::Layered(ls) => ls.iter().map(len).sum(),
        Array::External(e) => len(&e.data),
    }
}

fn constant(a: &Array) -> Option<f64> {
    match a {
        Array::Const(v) => Some(*v),
        Array::ConstInt(v) => Some(*v as f64),
        Array::External(e) => constant(&e.data),
        _ => None,
    }
}

/// `cells` is the model's cell count: a constant on both sides is one number, a constant
/// against values stands for as many values as the other side has, or the model's cells.
fn array(x: &Array, y: &Array, cells: Option<usize>, p: &mut Parity, at: &dyn Fn() -> String) {
    if let (Some(a), Some(b)) = (constant(x), constant(y)) {
        p.number(a, b, at);
        return;
    }
    if let (Array::Layered(a), Array::Layered(b)) = (x, y) {
        if a.len() == b.len() {
            let per = cells.map(|c| c / a.len().max(1));
            a.iter().zip(b).for_each(|(s, t)| array(s, t, per, p, at));
            return;
        }
    }
    let n = len(x).or(len(y)).or(cells).unwrap_or(1);
    let (a, b) = (x.values(n), y.values(n));
    if a.len() != b.len() {
        p.unpaired(format!("{}: {} values became {}", at(), a.len(), b.len()));
        return;
    }
    a.iter().zip(&b).for_each(|(s, t)| p.number(*s, *t, at));
}
