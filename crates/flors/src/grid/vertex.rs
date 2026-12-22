//! Layers of identical polygon cells (MODFLOW 6 DISV), as FloPy's `VertexGrid`.
use super::coords::{shoelace, Georef};
use super::geom::Xy;
use super::{check_len, contains_mpl, extent_of, layers, thickness, GridError};

/// One CELL2D row: the cell centre and its vertex numbers (zero-based, clockwise).
#[derive(Debug, Clone, PartialEq)]
pub struct Cell2d {
    pub xc: f64,
    pub yc: f64,
    pub iverts: Vec<usize>,
}

/// A vertex grid. `top` has one value per cell2d; `botm` and `idomain` are layer by layer.
#[derive(Debug, Clone, PartialEq)]
pub struct VertexGrid {
    vertices: Vec<Xy>,
    cell2d: Vec<Cell2d>,
    top: Vec<f64>,
    botm: Vec<f64>,
    idomain: Option<Vec<i64>>,
    nlay: usize,
    georef: Georef,
}

impl VertexGrid {
    /// Build from model-coordinate `vertices` (vertex number = position), `cell2d`,
    /// `top` (ncpl) and `botm` (nlay*ncpl).
    pub fn new(
        vertices: Vec<Xy>,
        cell2d: Vec<Cell2d>,
        top: Vec<f64>,
        botm: Vec<f64>,
    ) -> Result<Self, GridError> {
        let ncpl = cell2d.len();
        if ncpl == 0 {
            return Err(GridError::Shape("cell2d must not be empty".into()));
        }
        check_cells(&cell2d, vertices.len())?;
        check_len("top", top.len(), ncpl)?;
        let nlay = layers("botm", botm.len(), ncpl)?;
        Ok(VertexGrid {
            vertices,
            cell2d,
            top,
            botm,
            idomain: None,
            nlay,
            georef: Georef::default(),
        })
    }

    /// Attach an idomain array (nlay*ncpl).
    pub fn with_idomain(mut self, idomain: Vec<i64>) -> Result<Self, GridError> {
        check_len("idomain", idomain.len(), self.nnodes())?;
        self.idomain = Some(idomain);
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
    /// Number of layers.
    pub fn nlay(&self) -> usize {
        self.nlay
    }
    /// Cells per layer.
    pub fn ncpl(&self) -> usize {
        self.cell2d.len()
    }
    /// Cells in the grid.
    pub fn nnodes(&self) -> usize {
        self.nlay * self.ncpl()
    }
    /// Number of vertices.
    pub fn nvert(&self) -> usize {
        self.vertices.len()
    }
    /// `(nlay, ncpl)`.
    pub fn shape(&self) -> (usize, usize) {
        (self.nlay, self.ncpl())
    }
    /// The CELL2D rows as given.
    pub fn cell2d(&self) -> &[Cell2d] {
        &self.cell2d
    }
    /// Vertex numbers of every cell.
    pub fn iverts(&self) -> Vec<Vec<usize>> {
        self.cell2d.iter().map(|c| c.iverts.clone()).collect()
    }
    /// Top elevation per cell of layer 1.
    pub fn top(&self) -> &[f64] {
        &self.top
    }
    /// Bottom elevation per cell.
    pub fn botm(&self) -> &[f64] {
        &self.botm
    }
    /// The idomain array, if one was given.
    pub fn idomain(&self) -> Option<&[i64]> {
        self.idomain.as_deref()
    }

    /// Every vertex in real-world coordinates.
    pub fn verts(&self) -> Vec<Xy> {
        self.vertices
            .iter()
            .map(|v| {
                let (x, y) = self.georef.to_world(v[0], v[1]);
                [x, y]
            })
            .collect()
    }

    /// Real-world x and y of every cell centre (ncpl each).
    pub fn xycellcenters(&self) -> (Vec<f64>, Vec<f64>) {
        self.cell2d
            .iter()
            .map(|c| world(self.georef, c.xc, c.yc))
            .unzip()
    }

    /// Mid-cell elevation of every cell (nlay*ncpl).
    pub fn zcellcenters(&self) -> Vec<f64> {
        let tb = self.top_botm();
        let n = self.ncpl();
        (0..self.nnodes())
            .map(|i| (tb[i] + tb[i + n]) / 2.0)
            .collect()
    }

    /// Real-world corners of one cell, in cell2d order.
    pub fn cell_vertices(&self, icell2d: usize) -> Vec<Xy> {
        self.cell2d[icell2d]
            .iverts
            .iter()
            .map(|iv| {
                let v = self.vertices[*iv];
                let (x, y) = world(self.georef, v[0], v[1]);
                [x, y]
            })
            .collect()
    }

    /// Real-world x and y of the corners of every cell, cell by cell.
    pub fn xyvertices(&self) -> (Vec<Vec<f64>>, Vec<Vec<f64>>) {
        (0..self.ncpl())
            .map(|c| self.cell_vertices(c).iter().map(|p| (p[0], p[1])).unzip())
            .unzip()
    }

    /// `[xmin, xmax, ymin, ymax]` of the real-world cell corners.
    pub fn extent(&self) -> [f64; 4] {
        let (xv, yv) = self.xyvertices();
        extent_of(&xv.concat(), &yv.concat())
    }

    /// Top followed by every layer bottom ((nlay+1)*ncpl).
    pub fn top_botm(&self) -> Vec<f64> {
        let mut v = self.top.clone();
        v.extend(&self.botm);
        v
    }

    /// Thickness of every cell (top minus bottom).
    pub fn cell_thickness(&self) -> Vec<f64> {
        thickness(&self.top_botm(), self.ncpl())
    }

    /// Plan area of every cell of one layer, from its real-world corners.
    pub fn area(&self) -> Vec<f64> {
        let (xv, yv) = self.xyvertices();
        xv.iter().zip(&yv).map(|(x, y)| shoelace(x, y)).collect()
    }

    /// Cell2d number holding the real-world point `(x, y)`; on a shared edge the lowest
    /// number wins. `None` outside the grid.
    pub fn intersect(&self, x: f64, y: f64) -> Option<usize> {
        let (xv, yv) = self.xyvertices();
        (0..self.ncpl()).find(|c| contains_mpl([x, y], &xv[*c], &yv[*c]))
    }

    /// As [`intersect`](Self::intersect) for a point in model coordinates.
    pub fn intersect_local(&self, x: f64, y: f64) -> Option<usize> {
        let (wx, wy) = self.georef.to_world(x, y);
        self.intersect(wx, wy)
    }

    /// `(layer, cell2d)` of a real-world point; `None` when outside in plan or in z.
    /// A shared face goes to the upper layer.
    pub fn intersect_z(&self, x: f64, y: f64, z: f64) -> Option<(usize, usize)> {
        let c = self.intersect(x, y)?;
        let tb = self.top_botm();
        let n = self.ncpl();
        let layer = (0..self.nlay).find(|l| tb[l * n + c] >= z && z >= tb[(l + 1) * n + c])?;
        Some((layer, c))
    }

    /// Zero-based node number of a layer and cell2d.
    pub fn get_node(&self, layer: usize, icell2d: usize) -> usize {
        layer * self.ncpl() + icell2d
    }

    pub(crate) fn cell_polygons(&self) -> Vec<Vec<Xy>> {
        (0..self.ncpl()).map(|c| self.cell_vertices(c)).collect()
    }
}

/// FloPy transforms vertex-grid coordinates only when an offset or rotation is set.
pub(crate) fn world(g: Georef, x: f64, y: f64) -> (f64, f64) {
    if g.is_set() {
        g.to_world(x, y)
    } else {
        (x, y)
    }
}

pub(crate) fn check_cells(cells: &[Cell2d], nvert: usize) -> Result<(), GridError> {
    for (i, c) in cells.iter().enumerate() {
        if c.iverts.len() < 3 {
            return Err(GridError::Shape(format!(
                "cell {i} has fewer than 3 vertices"
            )));
        }
        if let Some(v) = c.iverts.iter().find(|v| **v >= nvert) {
            return Err(GridError::Shape(format!(
                "cell {i} uses vertex {v}, but there are only {nvert}"
            )));
        }
    }
    Ok(())
}
