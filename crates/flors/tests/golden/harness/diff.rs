//! Value differences between two output files of the same kind, record by record, by the
//! rule of `Diff` in `scripts/golden_summary.py`: relative to the second file's value.
use super::fnv;
use super::series::Reader;
use std::io;
use std::path::Path;

/// Largest difference found, and where.
#[derive(Debug, Clone, Default)]
pub struct Worst {
    /// Largest |a - b|.
    pub abs: f64,
    /// Largest |a - b| / |b|.
    pub rel: f64,
    /// Values whose bits differ.
    pub n_diff: usize,
    /// Values NaN on one side only.
    pub nan_mismatch: usize,
    /// Where the largest absolute difference is: file and series.
    pub at: String,
    /// Set when the two files do not hold the same records.
    pub structure: Option<String>,
}

impl Worst {
    /// Take the larger of two results.
    pub fn merge(&mut self, o: &Worst) {
        if o.abs > self.abs {
            self.abs = o.abs;
            self.at = o.at.clone();
        }
        self.rel = self.rel.max(o.rel);
        self.n_diff += o.n_diff;
        self.nan_mismatch += o.nan_mismatch;
        if self.structure.is_none() {
            self.structure = o.structure.clone();
        }
    }

    /// Fold one pair of value slices.
    pub fn add(&mut self, x: &[f64], y: &[f64], at: &str) {
        if x.len() != y.len() {
            self.structure
                .get_or_insert(format!("{at}: {} values vs {}", x.len(), y.len()));
            return;
        }
        for (&a, &b) in x.iter().zip(y) {
            if fnv::float_word(a) == fnv::float_word(b) {
                continue;
            }
            self.n_diff += 1;
            if a.is_nan() != b.is_nan() {
                self.nan_mismatch += 1;
                continue;
            }
            let d = (a - b).abs();
            if d > self.abs {
                self.abs = d;
                self.at = at.to_string();
            }
            self.rel = self.rel.max(d / b.abs().max(f64::MIN_POSITIVE));
        }
    }
}

/// Differences of file `a` from file `b`, both read as `kind`; raw files compare bytes.
pub fn files(a: &Path, b: &Path, kind: &str, label: &str) -> io::Result<Worst> {
    let mut w = Worst::default();
    let (Some(ra), Some(rb)) = (Reader::open(a, kind)?, Reader::open(b, kind)?) else {
        if std::fs::read(a)? != std::fs::read(b)? {
            w.structure = Some(format!("{label}: raw bytes differ"));
        }
        return Ok(w);
    };
    if ra.len() != rb.len() {
        w.structure = Some(format!("{label}: {} records vs {}", ra.len(), rb.len()));
        return Ok(w);
    }
    for i in 0..ra.len() {
        let (x, y) = (ra.record(i)?, rb.record(i)?);
        let at = format!("{label} {}", x.name);
        if x.name != y.name || x.words.len() != y.words.len() {
            w.structure
                .get_or_insert(format!("{at}: record {i} differs in layout"));
            continue;
        }
        w.add(&x.floats, &y.floats, &at);
    }
    Ok(w)
}
