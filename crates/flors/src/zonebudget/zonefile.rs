//! The zone file zbud6 reads (FloPy's `ZoneFile6`): NCELLS, then the IZONE array.
use std::io;

/// A zone number per model cell, written as zbud6's zone file.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneFile6 {
    /// Zone of every cell, in C order of `shape` (layer, then row, then column).
    pub izone: Vec<i64>,
    /// Shape of the zone array: `[nlay, nrow, ncol]`, `[nlay, ncpl]` or `[nodes]`.
    pub shape: Vec<usize>,
    /// File name relative to the zone budget folder; set by `ZoneBudget6::add_zone_file`.
    pub filename: String,
    /// File extension, `.zon` unless given.
    pub extension: String,
    /// Zone names in place of `ZONE_n`, blanks replaced by `_` as FloPy does.
    pub aliases: Vec<(i64, String)>,
    /// Write IZONE LAYERED, one INTERNAL array per layer. FloPy always writes one array;
    /// zbud6 reads both, and LAYERED needs a layered grid in the binary grid file.
    pub layered: bool,
}

fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.into())
}

impl ZoneFile6 {
    /// Zones `izone` (C order) of an array of `shape`.
    pub fn new(izone: Vec<i64>, shape: Vec<usize>) -> io::Result<Self> {
        let n: usize = shape.iter().product();
        if n != izone.len() {
            return Err(invalid(format!(
                "{} zone values for an array of shape {shape:?}",
                izone.len()
            )));
        }
        Ok(ZoneFile6 {
            izone,
            shape,
            filename: String::new(),
            extension: ".zon".into(),
            aliases: Vec::new(),
            layered: false,
        })
    }

    /// The same zones with another file extension (a leading dot is added when missing).
    pub fn with_extension(mut self, ext: &str) -> Self {
        self.extension = match ext.starts_with('.') {
            true => ext.to_string(),
            false => format!(".{ext}"),
        };
        self
    }

    /// Number of cells, as FloPy's `ncells` (the size of the zone array).
    pub fn ncells(&self) -> usize {
        self.izone.len()
    }

    /// Zone numbers other than 0, sorted (FloPy's `allzones`).
    pub fn allzones(&self) -> Vec<i64> {
        let mut z: Vec<i64> = self.izone.iter().copied().filter(|&z| z != 0).collect();
        z.sort_unstable();
        z.dedup();
        z
    }

    /// FloPy's `_zonenamedict`: every zone with its name, `ZONE_n` or its alias.
    pub fn zone_names(&self) -> Vec<(i64, String)> {
        let alias = |z: i64| self.aliases.iter().find(|(a, _)| *a == z);
        let name = |z: i64| alias(z).map_or(format!("ZONE_{z}"), |(_, n)| n.clone());
        self.allzones().into_iter().map(|z| (z, name(z))).collect()
    }

    /// Name zones, as FloPy's `aliases`. Words are joined with `_`; zone numbers that are
    /// not in the array are dropped and returned, where FloPy prints a warning for each.
    pub fn set_aliases(&mut self, aliases: &[(i64, &str)]) -> Vec<i64> {
        let zones = self.allzones();
        let mut dropped = Vec::new();
        self.aliases.clear();
        for &(z, a) in aliases {
            if zones.contains(&z) {
                let joined = a.split_whitespace().collect::<Vec<_>>().join("_");
                match self.aliases.iter_mut().find(|(k, _)| *k == z) {
                    Some(slot) => slot.1 = joined,
                    None => self.aliases.push((z, joined)),
                }
            } else {
                dropped.push(z);
            }
        }
        dropped
    }

    /// The file text, `line_length` values per line, as FloPy's `write_input` writes it.
    pub fn render(&self, line_length: usize) -> io::Result<String> {
        if line_length == 0 {
            return Err(invalid("line_length must be at least 1"));
        }
        let mut s = format!(
            "BEGIN DIMENSIONS\n    NCELLS  {}\nEND DIMENSIONS\n\n",
            self.ncells()
        );
        s.push_str("BEGIN GRIDDATA\n");
        if self.layered {
            if self.shape.len() < 2 {
                return Err(invalid(
                    "LAYERED zones need a layered zone array (nlay first)",
                ));
            }
            s.push_str("  IZONE LAYERED\n");
            let per_layer = self.ncells() / self.shape[0].max(1);
            for layer in self.izone.chunks(per_layer.max(1)) {
                push_array(&mut s, layer, line_length);
            }
        } else {
            s.push_str("  IZONE\n");
            push_array(&mut s, &self.izone, line_length);
        }
        s.push_str("END GRIDDATA\n");
        Ok(s)
    }
}

fn push_array(s: &mut String, values: &[i64], line_length: usize) {
    s.push_str("  INTERNAL FACTOR 1 IPRN 0\n");
    for line in values.chunks(line_length) {
        for v in line {
            s.push_str(&format!("  {v}"));
        }
        s.push('\n');
    }
    if values.is_empty() {
        s.push('\n');
    }
}
