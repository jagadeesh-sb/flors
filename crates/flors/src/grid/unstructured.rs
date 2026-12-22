//! Cells numbered one by one (MODFLOW 6 DISU), as FloPy's `UnstructuredGrid`.
use super::coords::{shoelace, Georef};
use super::geom::Xy;
use super::vertex::{check_cells, world, Cell2d};
use super::{check_len, contains_mpl, extent_of, GridError};

/// An unstructured grid. `cell2d` holds either one entry per node or, when every layer
/// shares the same plan, one entry per cell of a layer (`ncpl[0]` entries).
#[derive(Debug, Clone, PartialEq)]
pub struct UnstructuredGrid {
    vertices: Vec<Xy>,
    cell2d: Vec<Cell2d>,
    top: Vec<f64>,
    botm: Vec<f64>,
    ncpl: Vec<usize>,
    iac: Option<Vec<usize>>,
    ja: Option<Vec<usize>>,
    ihc: Option<Vec<i64>>,
    georef: Georef,
}

impl UnstructuredGrid {
    /// Build from model-coordinate `vertices`, `cell2d`, per-node `top` and `botm`, and the
    /// cells per layer `ncpl` (default: one layer holding every cell2d entry).
    pub fn new(
        vertices: Vec<Xy>,
        cell2d: Vec<Cell2d>,
        top: Vec<f64>,
        botm: Vec<f64>,
        ncpl: Option<Vec<usize>>,
    ) -> Result<Self, GridError> {
        if cell2d.is_empty() {
            return Err(GridError::Shape("cell2d must not be empty".into()));
        }
        check_cells(&cell2d, vertices.len())?;
        let ncpl = ncpl.unwrap_or_else(|| vec![cell2d.len()]);
        let nnodes: usize = ncpl.iter().sum();
        let varies = ncpl[0] != cell2d.len();
        if varies {
            check_len("cell2d", cell2d.len(), nnodes)?;
        } else if ncpl.iter().any(|n| *n != cell2d.len()) {
            return Err(GridError::Shape(format!(
                "ncpl {ncpl:?} must all equal the {} cell2d entries",
                cell2d.len()
            )));
        }
        check_len("top", top.len(), nnodes)?;
        check_len("botm", botm.len(), nnodes)?;
        Ok(UnstructuredGrid {
            vertices,
            cell2d,
            top,
            botm,
            ncpl,
            iac: None,
            ja: None,
            ihc: None,
            georef: Georef::default(),
        })
    }

    /// Attach the DISU connection arrays (`iac` per node; `ja` and `ihc` per connection).
    pub fn with_connections(
        mut self,
        iac: Vec<usize>,
        ja: Vec<usize>,
        ihc: Vec<i64>,
    ) -> Result<Self, GridError> {
        check_len("iac", iac.len(), self.nnodes())?;
        check_len("ja", ja.len(), iac.iter().sum())?;
        check_len("ihc", ihc.len(), ja.len())?;
        self.iac = Some(iac);
        self.ja = Some(ja);
        self.ihc = Some(ihc);
        Ok(self)
    }

    /// Place the grid in the world: offset of the model origin and rotation in degrees.
    pub fn with_georef(mut self, xoff: f64, yoff: f64, angrot: f64) -> Self {
        self.georef = Georef::new(xoff, yoff, angrot);
        self
    }

    /// Offset and rotation.
    pub fn georef(&self) -> Georef {
        self.georef
    }
    /// Number of layers (length of `ncpl`).
    pub fn nlay(&self) -> usize {
        self.ncpl.len()
    }
    /// Cells in each layer.
    pub fn ncpl(&self) -> &[usize] {
        &self.ncpl
    }
    /// Cells in the grid.
    pub fn nnodes(&self) -> usize {
        self.ncpl.iter().sum()
    }
    /// Number of vertices.
    pub fn nvert(&self) -> usize {
        self.vertices.len()
    }
    /// True when each node has its own cell2d entry rather than one plan for all layers.
    pub fn grid_varies_by_layer(&self) -> bool {
        self.ncpl[0] != self.cell2d.len()
    }
    /// The CELL2D rows as given.
    pub fn cell2d(&self) -> &[Cell2d] {
        &self.cell2d
    }
    /// Top elevation per node.
    pub fn top(&self) -> &[f64] {
        &self.top
    }
    /// Bottom elevation per node.
    pub fn botm(&self) -> &[f64] {
        &self.botm
    }
    /// Connections per node, if given.
    pub fn iac(&self) -> Option<&[usize]> {
        self.iac.as_deref()
    }
    /// Connected node numbers, if given.
    pub fn ja(&self) -> Option<&[usize]> {
        self.ja.as_deref()
    }
    /// Horizontal-connection flags, if given.
    pub fn ihc(&self) -> Option<&[i64]> {
        self.ihc.as_deref()
    }

    /// First node and one past the last node of a layer.
    pub fn get_layer_node_range(&self, layer: usize) -> (usize, usize) {
        let start: usize = self.ncpl[..layer].iter().sum();
        (start, start + self.ncpl[layer])
    }

    /// Real-world x and y of every cell2d centre.
    pub fn xycellcenters(&self) -> (Vec<f64>, Vec<f64>) {
        self.cell2d
            .iter()
            .map(|c| world(self.georef, c.xc, c.yc))
            .unzip()
    }

    /// Mid-cell elevation of every node.
    pub fn zcellcenters(&self) -> Vec<f64> {
        self.top
            .iter()
            .zip(&self.botm)
            .map(|(t, b)| (t + b) / 2.0)
            .collect()
    }

    /// Real-world corners of cell2d entry `i`.
    pub fn cell_vertices(&self, i: usize) -> Vec<Xy> {
        self.cell2d[i]
            .iverts
            .iter()
            .map(|iv| {
                let v = self.vertices[*iv];
                let (x, y) = world(self.georef, v[0], v[1]);
                [x, y]
            })
            .collect()
    }

    /// Real-world x and y of the corners of every cell2d entry.
    pub fn xyvertices(&self) -> (Vec<Vec<f64>>, Vec<Vec<f64>>) {
        (0..self.cell2d.len())
            .map(|c| self.cell_vertices(c).iter().map(|p| (p[0], p[1])).unzip())
            .unzip()
    }

    /// `[xmin, xmax, ymin, ymax]` of the real-world cell corners.
    pub fn extent(&self) -> [f64; 4] {
        let (xv, yv) = self.xyvertices();
        extent_of(&xv.concat(), &yv.concat())
    }

    /// Top of every node followed by the bottom of every node (2*nnodes).
    pub fn top_botm(&self) -> Vec<f64> {
        let mut v = self.top.clone();
        v.extend(&self.botm);
        v
    }

    /// Thickness of every node (top minus bottom).
    pub fn cell_thickness(&self) -> Vec<f64> {
        self.top
            .iter()
            .zip(&self.botm)
            .map(|(t, b)| t - b)
            .collect()
    }

    /// Plan area of every node; a shared plan is repeated for each layer, as in FloPy.
    pub fn area(&self) -> Vec<f64> {
        let (xv, yv) = self.xyvertices();
        let one: Vec<f64> = xv.iter().zip(&yv).map(|(x, y)| shoelace(x, y)).collect();
        if one.len() == self.ncpl[0] {
            one.repeat(self.nlay())
        } else {
            one
        }
    }

    /// Node holding the real-world point `(x, y)` (searching the first layer's plan when
    /// layers share it); on a shared edge the lowest number wins. `None` outside.
    pub fn intersect(&self, x: f64, y: f64) -> Option<usize> {
        self.search(x, y, None)
    }

    /// As [`intersect`](Self::intersect) for a point in model coordinates.
    pub fn intersect_local(&self, x: f64, y: f64) -> Option<usize> {
        let (wx, wy) = self.georef.to_world(x, y);
        self.search(wx, wy, None)
    }

    /// Node holding the real-world point `(x, y, z)`; a shared face goes to the upper node.
    pub fn intersect_z(&self, x: f64, y: f64, z: f64) -> Option<usize> {
        self.search(x, y, Some(z))
    }

    fn search(&self, x: f64, y: f64, z: Option<f64>) -> Option<usize> {
        let (xv, yv) = self.xyvertices();
        let varies = self.grid_varies_by_layer();
        for c in 0..self.cell2d.len() {
            if !contains_mpl([x, y], &xv[c], &yv[c]) {
                continue;
            }
            let Some(z) = z else { return Some(c) };
            let mut node = c;
            for lay in 0..self.nlay() {
                if self.top[node] >= z && z >= self.botm[node] {
                    return Some(node);
                }
                if lay + 1 < self.nlay() && !varies {
                    node += self.ncpl[lay];
                }
            }
        }
        None
    }

    pub(crate) fn cell_polygons(&self) -> Vec<Vec<Xy>> {
        (0..self.cell2d.len())
            .map(|c| self.cell_vertices(c))
            .collect()
    }
}
