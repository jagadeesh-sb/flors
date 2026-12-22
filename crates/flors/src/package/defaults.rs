//! The definition files' default values, filled in as FloPy fills them when a package is
//! built without them.
use super::Package;
use crate::dfn::VarSpec;
use crate::value::{Array, Tok, Value};

/// One default as a token of the variable's type; `None` when the text does not parse.
fn token(kind: &str, text: &str) -> Option<Tok> {
    let t = text.trim();
    Some(match kind {
        "integer" => Tok::Int(t.parse().ok()?),
        k if k.starts_with("double") => Tok::Num(t.parse().ok()?),
        _ => Tok::Str(t.into()),
    })
}

impl Package {
    fn default_of(&self, v: &VarSpec, text: &str) -> Option<Value> {
        let kind = v.kind.as_str();
        if v.is_array() {
            return match token(kind, text)? {
                Tok::Int(i) => Some(Value::Array(Array::ConstInt(i))),
                Tok::Num(x) => Some(Value::Array(Array::Const(x))),
                _ => None,
            };
        }
        match kind {
            "keyword" => text
                .trim()
                .eq_ignore_ascii_case("true")
                .then_some(Value::Flag(true)),
            "integer" | "string" => match token(kind, text)? {
                Tok::Int(i) => Some(Value::Int(i)),
                t => Some(Value::Str(t.as_str()?.into())),
            },
            k if k.starts_with("double") => Some(Value::Num(token(kind, text)?.as_f64()?)),
            // A Python tuple of rows, e.g. TDIS "((1.0, 1, 1.0),)".
            "recarray" => {
                let inner = text
                    .trim()
                    .trim_start_matches('(')
                    .trim_end_matches([')', ',']);
                let rows = inner.split("),").map(|r| {
                    let vals = r.trim().trim_start_matches('(').trim_end_matches(')');
                    let cells = vals.split(',').map(str::trim).filter(|s| !s.is_empty());
                    let typed = cells.zip(&v.members).map(|(c, m)| {
                        let kind = self
                            .spec
                            .member(&v.block, m)
                            .map_or("string", |s| s.kind.as_str());
                        token(kind, c)
                    });
                    typed.collect::<Option<Vec<Tok>>>()
                });
                Some(Value::Rows(rows.collect::<Option<Vec<_>>>()?))
            }
            _ => None,
        }
    }

    /// Give every variable that has a default in the definition files, and no value yet,
    /// that default, as FloPy 3.12.0 does for a package built without it (DIS gets NLAY 1,
    /// NROW 2, NCOL 2, DELR 1.0, ...; TDIS one period of length 1.0; RCHA a period 1
    /// recharge of 0.001). Period-block defaults go into period 1. Returns the names filled.
    /// flors does not do this by itself: a package missing a required variable is refused
    /// on writing instead ([`Package::missing_required`]).
    pub fn fill_defaults(&mut self) -> Vec<String> {
        let mut filled = Vec::new();
        for (bname, vars) in &self.spec.blocks {
            let indexed = vars.iter().any(|v| v.block_variable);
            for v in self.spec.top_level(bname) {
                let Some(text) = &v.default_value else {
                    continue;
                };
                if self.has_data(&v.name) {
                    continue;
                }
                let Some(val) = self.default_of(v, text) else {
                    continue;
                };
                let header = if indexed {
                    vec![Tok::Int(1)]
                } else {
                    Vec::new()
                };
                self.put(bname, header, &v.name, val);
                filled.push(v.name.clone());
            }
        }
        filled
    }
}
