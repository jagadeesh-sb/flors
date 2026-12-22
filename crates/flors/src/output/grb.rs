//! Binary grid files (`.grb`) written by the DIS, DISV and DISU packages (FloPy's `MfGrdFile`).
//!
//! Layout: four 50-character lines (`GRID <type>`, `VERSION n`, `NTXT n`, `LENTXT n`), then
//! NTXT definition lines of LENTXT characters (`NAME TYPE NDIM n dims...`), then the values
//! of each definition in the same order. The reader follows the definitions, so every grid
//! type MODFLOW 6 writes (DIS, DISV, DISU, DIS2D, DISV2D, DISV1D) is read the same way.
use super::bytes::{bad, read_file, Cursor};
use std::io;
use std::path::Path;

/// The value of one grid variable.
#[derive(Debug, Clone, PartialEq)]
pub enum GrbValue {
    /// INTEGER with NDIM 0.
    Int(i32),
    /// DOUBLE (or SINGLE, widened) with NDIM 0.
    Double(f64),
    /// INTEGER array, stored order.
    Ints(Vec<i32>),
    /// DOUBLE (or SINGLE, widened) array, stored order.
    Doubles(Vec<f64>),
    /// CHARACTER array (the CRS text of version 2 files), blanks removed.
    Text(String),
}

/// One definition line and its value.
#[derive(Debug, Clone, PartialEq)]
pub struct GrbEntry {
    /// Variable name, e.g. `IA`.
    pub key: String,
    /// INTEGER, DOUBLE, SINGLE or CHARACTER.
    pub dtype: String,
    /// Number of dimensions (0 for a scalar).
    pub ndim: usize,
    /// Dimensions slowest first, as FloPy reports them (VERTICES is (nvert, 2)).
    pub shape: Vec<usize>,
    /// The value.
    pub value: GrbValue,
}

/// A binary grid file.
#[derive(Debug, Clone)]
pub struct GrbFile {
    /// DIS, DISV, DISU, DIS2D, DISV2D or DISV1D.
    pub grid_type: String,
    /// File version (2 when a CRS is stored).
    pub version: i32,
    /// Every variable, in file order.
    pub entries: Vec<GrbEntry>,
}

impl GrbFile {
    /// Read a grid file.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::from_bytes(&read_file(path.as_ref())?)
    }

    /// Read a grid file already in memory.
    pub fn from_bytes(b: &[u8]) -> io::Result<Self> {
        let mut c = Cursor::new(b);
        let word = |c: &mut Cursor| -> io::Result<String> {
            let line = c.text(50)?;
            line.split_whitespace()
                .nth(1)
                .map(str::to_string)
                .ok_or_else(|| bad(format!("bad grid file header line: {line:?}")))
        };
        let grid_type = word(&mut c)?;
        let version = num(&word(&mut c)?)?;
        let ntxt = num::<usize>(&word(&mut c)?)?;
        let lentxt = num::<usize>(&word(&mut c)?)?;
        let mut defs = Vec::new();
        for _ in 0..ntxt {
            let line = c.text(lentxt)?;
            if line.starts_with('#') {
                continue;
            }
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.len() < 4 {
                return Err(bad(format!("bad grid file definition: {line:?}")));
            }
            let ndim = num::<usize>(t[3])?;
            let mut shape = Vec::new();
            if ndim > 0 {
                for s in t.iter().skip(4).take(ndim) {
                    shape.push(num::<usize>(s)?);
                }
                shape.reverse();
            }
            defs.push((t[0].to_string(), t[1].to_string(), ndim, shape));
        }
        let mut entries = Vec::with_capacity(defs.len());
        for (key, dtype, ndim, shape) in defs {
            let n: usize = shape.iter().product();
            let value = match (dtype.as_str(), ndim) {
                ("INTEGER", 0) => GrbValue::Int(c.i32()?),
                ("DOUBLE", 0) => GrbValue::Double(c.f64()?),
                ("SINGLE", 0) => GrbValue::Double(c.f32()? as f64),
                ("INTEGER", _) => {
                    GrbValue::Ints((0..n).map(|_| c.i32()).collect::<io::Result<_>>()?)
                }
                ("DOUBLE", _) => {
                    GrbValue::Doubles((0..n).map(|_| c.f64()).collect::<io::Result<_>>()?)
                }
                ("SINGLE", _) => GrbValue::Doubles(
                    (0..n)
                        .map(|_| c.f32().map(f64::from))
                        .collect::<io::Result<_>>()?,
                ),
                ("CHARACTER", d) if d > 0 => GrbValue::Text(c.text(n)?),
                _ => return Err(bad(format!("unknown grid file type {dtype} for {key}"))),
            };
            entries.push(GrbEntry {
                key,
                dtype,
                ndim,
                shape,
                value,
            });
        }
        Ok(GrbFile {
            grid_type,
            version,
            entries,
        })
    }

    /// A variable by name.
    pub fn get(&self, key: &str) -> Option<&GrbValue> {
        self.entries.iter().find(|e| e.key == key).map(|e| &e.value)
    }

    fn int(&self, key: &str) -> Option<usize> {
        match self.get(key)? {
            GrbValue::Int(v) => usize::try_from(*v).ok(),
            _ => None,
        }
    }

    fn double(&self, key: &str) -> Option<f64> {
        match self.get(key)? {
            GrbValue::Double(v) => Some(*v),
            _ => None,
        }
    }

    /// An integer array by name.
    pub fn ints(&self, key: &str) -> Option<&[i32]> {
        match self.get(key)? {
            GrbValue::Ints(v) => Some(v),
            _ => None,
        }
    }

    /// A floating point array by name.
    pub fn doubles(&self, key: &str) -> Option<&[f64]> {
        match self.get(key)? {
            GrbValue::Doubles(v) => Some(v),
            _ => None,
        }
    }

    /// Layers (DIS and DISV only).
    pub fn nlay(&self) -> Option<usize> {
        self.int("NLAY")
    }

    /// Rows (DIS only).
    pub fn nrow(&self) -> Option<usize> {
        self.int("NROW")
    }

    /// Columns (DIS only).
    pub fn ncol(&self) -> Option<usize> {
        self.int("NCOL")
    }

    /// Cells per layer (DISV only).
    pub fn ncpl(&self) -> Option<usize> {
        self.int("NCPL")
    }

    /// Number of cells: NCELLS, or NODES for DISU.
    pub fn nodes(&self) -> Option<usize> {
        self.int("NCELLS").or_else(|| self.int("NODES"))
    }

    /// Entries in the connection array JA.
    pub fn nja(&self) -> Option<usize> {
        self.int("NJA")
    }

    /// Grid shape as FloPy gives it: (nlay, nrow, ncol), (nlay, ncpl) or (nodes,).
    pub fn shape(&self) -> Option<Vec<usize>> {
        Some(match self.grid_type.as_str() {
            "DIS" => vec![self.nlay()?, self.nrow()?, self.ncol()?],
            "DIS2D" => vec![self.nrow()?, self.ncol()?],
            "DISV" => vec![self.nlay()?, self.ncpl()?],
            "DISV2D" | "DISV1D" | "DISU" => vec![self.nodes()?],
            _ => return None,
        })
    }

    /// x origin, y origin and rotation angle.
    pub fn origin(&self) -> Option<(f64, f64, f64)> {
        Some((
            self.double("XORIGIN")?,
            self.double("YORIGIN")?,
            self.double("ANGROT")?,
        ))
    }

    /// Cell bottoms (BOTM, or BOT for DISU).
    pub fn bot(&self) -> Option<&[f64]> {
        self.doubles("BOTM").or_else(|| self.doubles("BOT"))
    }

    /// Zero-based IA: connections of cell n are `ja[ia[n]..ia[n + 1]]`, the cell itself first.
    pub fn ia(&self) -> Option<Vec<i64>> {
        Some(self.ints("IA")?.iter().map(|&v| v as i64 - 1).collect())
    }

    /// Zero-based JA.
    pub fn ja(&self) -> Option<Vec<i64>> {
        Some(self.ints("JA")?.iter().map(|&v| v as i64 - 1).collect())
    }

    /// Zero-based IAVERT (DISV, and DISU when vertices are given).
    pub fn iavert(&self) -> Option<Vec<i64>> {
        Some(self.ints("IAVERT")?.iter().map(|&v| v as i64 - 1).collect())
    }

    /// Zero-based JAVERT; a cell's vertex list repeats its first vertex at the end.
    pub fn javert(&self) -> Option<Vec<i64>> {
        Some(self.ints("JAVERT")?.iter().map(|&v| v as i64 - 1).collect())
    }

    /// Zero-based vertex numbers of each cell (FloPy's `iverts`), first vertex repeated last.
    pub fn iverts(&self) -> Option<Vec<Vec<i64>>> {
        let (ia, ja) = (self.iavert()?, self.javert()?);
        let span = |w: &[i64]| ja[w[0] as usize..w[1] as usize].to_vec();
        Some(ia.windows(2).map(span).collect())
    }

    /// (x, y) of every vertex.
    pub fn verts(&self) -> Option<Vec<[f64; 2]>> {
        Some(self.doubles("VERTICES")?.as_chunks::<2>().0.to_vec())
    }

    /// (x, y) of every cell centre.
    pub fn cellcenters(&self) -> Option<Vec<[f64; 2]>> {
        let (x, y) = (self.doubles("CELLX")?, self.doubles("CELLY")?);
        Some(x.iter().zip(y).map(|(&a, &b)| [a, b]).collect())
    }

    /// The CRS text of a version 2 file.
    pub fn crs(&self) -> Option<&str> {
        match self.get("CRS")? {
            GrbValue::Text(s) => Some(s),
            _ => None,
        }
    }
}

fn num<T: std::str::FromStr>(s: &str) -> io::Result<T> {
    s.parse()
        .map_err(|_| bad(format!("expected a number in grid file, found {s:?}")))
}
