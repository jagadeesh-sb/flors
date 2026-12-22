//! A model's grid built from its discretisation package, as FloPy's `MFModel.modelgrid`:
//! DIS gives a [`StructuredGrid`], DISV a [`VertexGrid`], DISU an [`UnstructuredGrid`], each
//! placed with the package's XORIGIN, YORIGIN and ANGROT.
use crate::grid::{Cell2d, GridError, StructuredGrid, UnstructuredGrid, VertexGrid, Xy};
use crate::package::Package;
use crate::sim::Model;
use crate::value::{Tok, Value};

/// The grid of one model.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelGrid {
    /// From DIS.
    Structured(StructuredGrid),
    /// From DISV.
    Vertex(VertexGrid),
    /// From DISU.
    Unstructured(UnstructuredGrid),
}

fn shape_err(msg: String) -> GridError {
    GridError::Shape(msg)
}

fn int(p: &Package, name: &str) -> Result<usize, GridError> {
    match p.get(name) {
        Some(Value::Int(i)) if *i >= 0 => Ok(*i as usize),
        _ => Err(shape_err(format!("{} has no {name}", p.fname))),
    }
}

fn real(p: &Package, name: &str) -> f64 {
    match p.get(name) {
        Some(Value::Num(x)) => *x,
        Some(Value::Int(i)) => *i as f64,
        _ => 0.0,
    }
}

fn array(p: &Package, name: &str, n: usize) -> Result<Vec<f64>, GridError> {
    let v = p
        .get_array(name, n)
        .ok_or_else(|| shape_err(format!("{} has no {name} array", p.fname)))?;
    if v.len() != n {
        return Err(shape_err(format!(
            "{name} has {} values, expected {n}",
            v.len()
        )));
    }
    Ok(v)
}

/// IDOMAIN as written, or ones when it is left out, as FloPy fills it.
fn idomain(p: &Package, n: usize) -> Result<Vec<i64>, GridError> {
    match p.get_array("idomain", n) {
        Some(v) if v.len() == n => Ok(v.iter().map(|x| *x as i64).collect()),
        Some(v) => Err(shape_err(format!(
            "idomain has {} values, expected {n}",
            v.len()
        ))),
        None => Ok(vec![1; n]),
    }
}

fn num(t: &Tok) -> Option<f64> {
    match t {
        Tok::Str(s) => s.parse().ok(),
        t => t.as_f64(),
    }
}

/// VERTICES rows `iv xv yv`, placed by their one-based number.
fn vertices(p: &Package) -> Result<Vec<Xy>, GridError> {
    let rows = p.get_rows("vertices").unwrap_or_default();
    let mut out = vec![[f64::NAN; 2]; rows.len()];
    for r in &rows {
        let bad = || shape_err(format!("bad vertex row {r:?}"));
        let iv = r.first().and_then(num).ok_or_else(bad)? as usize;
        let slot = out.get_mut(iv.wrapping_sub(1)).ok_or_else(bad)?;
        *slot = [num(&r[1]).ok_or_else(bad)?, num(&r[2]).ok_or_else(bad)?];
    }
    Ok(out)
}

/// CELL2D rows `icell2d xc yc ncvert icvert...`, vertex numbers made zero-based.
fn cell2d(p: &Package) -> Result<Vec<Cell2d>, GridError> {
    let rows = p.get_rows("cell2d").unwrap_or_default();
    rows.iter()
        .map(|r| {
            let bad = || shape_err(format!("bad cell2d row {r:?}"));
            let v: Vec<f64> = r.iter().map(num).collect::<Option<_>>().ok_or_else(bad)?;
            let ncvert = *v.get(3).ok_or_else(bad)? as usize;
            let iverts = v.get(4..4 + ncvert).ok_or_else(bad)?;
            Ok(Cell2d {
                xc: v[1],
                yc: v[2],
                iverts: iverts.iter().map(|i| *i as usize - 1).collect(),
            })
        })
        .collect()
}

/// Cells per layer from the layer numbers DISU may store in IHC's diagonal entries, as
/// FloPy's `UnstructuredGrid.ncpl_from_ihc`: counts per distinct number, when the numbers
/// are consecutive; `None` otherwise.
pub fn ncpl_from_ihc(ihc: &[i64], iac: &[usize]) -> Option<Vec<usize>> {
    let mut pos = 0;
    let mut layers = Vec::with_capacity(iac.len());
    for n in iac {
        layers.push(*ihc.get(pos)?);
        pos += n;
    }
    layers.sort_unstable();
    let mut counts: Vec<(i64, usize)> = Vec::new();
    for l in layers {
        match counts.last_mut() {
            Some((k, c)) if *k == l => *c += 1,
            _ => counts.push((l, 1)),
        }
    }
    let consecutive = counts.windows(2).all(|w| w[1].0 - w[0].0 == 1);
    consecutive.then(|| counts.into_iter().map(|(_, c)| c).collect())
}

fn structured(p: &Package) -> Result<StructuredGrid, GridError> {
    let (nlay, nrow, ncol) = (int(p, "nlay")?, int(p, "nrow")?, int(p, "ncol")?);
    let ncpl = nrow * ncol;
    let g = StructuredGrid::new(
        array(p, "delr", ncol)?,
        array(p, "delc", nrow)?,
        array(p, "top", ncpl)?,
        array(p, "botm", nlay * ncpl)?,
    )?;
    g.with_idomain(idomain(p, nlay * ncpl)?)
}

fn vertex(p: &Package) -> Result<VertexGrid, GridError> {
    let (nlay, ncpl) = (int(p, "nlay")?, int(p, "ncpl")?);
    let g = VertexGrid::new(
        vertices(p)?,
        cell2d(p)?,
        array(p, "top", ncpl)?,
        array(p, "botm", nlay * ncpl)?,
    )?;
    g.with_idomain(idomain(p, nlay * ncpl)?)
}

fn unstructured(p: &Package) -> Result<UnstructuredGrid, GridError> {
    let nodes = int(p, "nodes")?;
    let ints = |name: &str, n: usize| -> Result<Vec<i64>, GridError> {
        Ok(array(p, name, n)?.iter().map(|x| *x as i64).collect())
    };
    let iac: Vec<usize> = ints("iac", nodes)?.iter().map(|x| *x as usize).collect();
    let nja = iac.iter().sum();
    let ihc = ints("ihc", nja)?;
    let ja: Vec<usize> = ints("ja", nja)?.iter().map(|x| *x as usize - 1).collect();
    let ncpl = ncpl_from_ihc(&ihc, &iac).unwrap_or_else(|| vec![nodes]);
    let g = UnstructuredGrid::new(
        vertices(p)?,
        cell2d(p)?,
        array(p, "top", nodes)?,
        array(p, "bot", nodes)?,
        Some(ncpl),
    )?;
    g.with_connections(iac, ja, ihc)
}

impl ModelGrid {
    /// Build the grid from a DIS, DISV or DISU package.
    pub fn from_package(p: &Package) -> Result<Self, GridError> {
        let (x, y, a) = (real(p, "xorigin"), real(p, "yorigin"), real(p, "angrot"));
        Ok(match p.package_type() {
            "dis" => ModelGrid::Structured(structured(p)?.with_georef(x, y, a)),
            "disv" => ModelGrid::Vertex(vertex(p)?.with_georef(x, y, a)),
            "disu" => ModelGrid::Unstructured(unstructured(p)?.with_georef(x, y, a)),
            t => return Err(shape_err(format!("no grid from a {t} package"))),
        })
    }

    /// FloPy's `grid_type`: structured, vertex or unstructured.
    pub fn grid_type(&self) -> &'static str {
        match self {
            ModelGrid::Structured(_) => "structured",
            ModelGrid::Vertex(_) => "vertex",
            ModelGrid::Unstructured(_) => "unstructured",
        }
    }

    /// Number of cells.
    pub fn nnodes(&self) -> usize {
        match self {
            ModelGrid::Structured(g) => g.nnodes(),
            ModelGrid::Vertex(g) => g.nnodes(),
            ModelGrid::Unstructured(g) => g.nnodes(),
        }
    }

    /// Cell centres in world coordinates, x then y, FloPy's `xcellcenters`, `ycellcenters`.
    pub fn xycellcenters(&self) -> (Vec<f64>, Vec<f64>) {
        match self {
            ModelGrid::Structured(g) => g.xycellcenters(),
            ModelGrid::Vertex(g) => g.xycellcenters(),
            ModelGrid::Unstructured(g) => g.xycellcenters(),
        }
    }

    /// `[xmin, xmax, ymin, ymax]` in world coordinates.
    pub fn extent(&self) -> [f64; 4] {
        match self {
            ModelGrid::Structured(g) => g.extent(),
            ModelGrid::Vertex(g) => g.extent(),
            ModelGrid::Unstructured(g) => g.extent(),
        }
    }
}

impl Model {
    /// The model's grid from its first DIS, DISV or DISU package (FloPy's `modelgrid`).
    pub fn modelgrid(&self) -> Result<ModelGrid, GridError> {
        let dis = self
            .packages
            .iter()
            .find(|p| matches!(p.package_type(), "dis" | "disv" | "disu"))
            .ok_or_else(|| shape_err(format!("model {} has no DIS, DISV or DISU", self.name)))?;
        ModelGrid::from_package(dis)
    }
}
