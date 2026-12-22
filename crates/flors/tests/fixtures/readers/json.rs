//! A small JSON reader for the FloPy fixtures, so the tests need no extra crates.
//!
//! Numbers are parsed with Rust's correctly rounded `f64` parser; Python writes floats with
//! `repr`, the shortest text that round-trips, so every fixture number comes back as the
//! exact double FloPy held. Python's `NaN`, `Infinity` and `-Infinity` tokens are accepted.

/// A JSON value.
#[derive(Debug, Clone)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    /// Member of an object; panics with the key name when it is missing.
    pub fn get(&self, key: &str) -> &J {
        self.opt(key)
            .unwrap_or_else(|| panic!("fixture has no key {key:?}"))
    }

    /// Member of an object, if present.
    pub fn opt(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Members of an object in file order.
    pub fn members(&self) -> &[(String, J)] {
        match self {
            J::Obj(m) => m,
            _ => panic!("fixture value is not an object: {self:?}"),
        }
    }

    pub fn arr(&self) -> &[J] {
        match self {
            J::Arr(v) => v,
            _ => panic!("fixture value is not an array: {self:?}"),
        }
    }

    pub fn f(&self) -> f64 {
        match self {
            J::Num(v) => *v,
            _ => panic!("fixture value is not a number: {self:?}"),
        }
    }

    pub fn i(&self) -> i64 {
        self.f() as i64
    }

    pub fn u(&self) -> usize {
        self.f() as usize
    }

    pub fn s(&self) -> &str {
        match self {
            J::Str(v) => v,
            _ => panic!("fixture value is not a string: {self:?}"),
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, J::Null)
    }

    pub fn floats(&self) -> Vec<f64> {
        self.arr().iter().map(J::f).collect()
    }

    pub fn strings(&self) -> Vec<String> {
        self.arr().iter().map(|v| v.s().to_string()).collect()
    }
}

/// Parse a whole JSON document.
pub fn parse(text: &str) -> J {
    let mut p = P {
        b: text.as_bytes(),
        i: 0,
    };
    let v = p.value();
    p.ws();
    assert_eq!(p.i, p.b.len(), "trailing text in fixture");
    v
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }

    fn eat(&mut self, word: &str) -> bool {
        let ok = self.b[self.i..].starts_with(word.as_bytes());
        if ok {
            self.i += word.len();
        }
        ok
    }

    fn value(&mut self) -> J {
        self.ws();
        let c = self.b[self.i];
        match c {
            b'{' => {
                self.i += 1;
                let mut m = Vec::new();
                loop {
                    self.ws();
                    if self.eat("}") {
                        return J::Obj(m);
                    }
                    self.eat(",");
                    self.ws();
                    let k = self.string();
                    self.ws();
                    assert!(self.eat(":"), "expected ':' at byte {}", self.i);
                    m.push((k, self.value()));
                }
            }
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                loop {
                    self.ws();
                    if self.eat("]") {
                        return J::Arr(v);
                    }
                    self.eat(",");
                    v.push(self.value());
                }
            }
            b'"' => J::Str(self.string()),
            _ if self.eat("null") => J::Null,
            _ if self.eat("true") => J::Bool(true),
            _ if self.eat("false") => J::Bool(false),
            _ if self.eat("NaN") => J::Num(f64::NAN),
            _ if self.eat("Infinity") => J::Num(f64::INFINITY),
            _ if self.eat("-Infinity") => J::Num(f64::NEG_INFINITY),
            _ => {
                let start = self.i;
                while self.i < self.b.len() && b"+-.eE0123456789".contains(&self.b[self.i]) {
                    self.i += 1;
                }
                let s = std::str::from_utf8(&self.b[start..self.i]).unwrap();
                J::Num(s.parse().unwrap_or_else(|_| panic!("bad number {s:?}")))
            }
        }
    }

    fn string(&mut self) -> String {
        assert!(self.eat("\""), "expected a string at byte {}", self.i);
        let mut out = String::new();
        loop {
            let c = self.b[self.i];
            self.i += 1;
            match c {
                b'"' => return out,
                b'\\' => {
                    let e = self.b[self.i];
                    self.i += 1;
                    match e {
                        b'n' => out.push('\n'),
                        b't' => out.push('\t'),
                        b'r' => out.push('\r'),
                        b'u' => {
                            let hex = std::str::from_utf8(&self.b[self.i..self.i + 4]).unwrap();
                            self.i += 4;
                            out.push(
                                char::from_u32(u32::from_str_radix(hex, 16).unwrap()).unwrap(),
                            );
                        }
                        other => out.push(other as char),
                    }
                }
                _ => out.push(c as char),
            }
        }
    }
}
