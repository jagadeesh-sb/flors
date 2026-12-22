//! Rows and columns of rectangular cells (MODFLOW 6 DIS), as FloPy's `StructuredGrid`.
use super::coords::{cumsum, pairwise_sum, shoelace, Georef};
use super::geom::Xy;
use super::{check_len, layers, GridError};

/// A structured grid. Arrays are flat in layer, row, column order; row 0 is the north edge.
#[derive(Debug, Clone, PartialEq)]
pub struct StructuredGrid {
    delr: Vec<f64>,
    delc: Vec<f64>,
    top: Vec<f64>,
    botm: Vec<f64>,
    idomain: Option<Vec<i64>>,
    nlay: usize,
    georef: Georef,
}

/// A located point: layer (when z was given and fell inside), row and column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lrc {
    pub layer: Option<usize>,
    pub row: usize,
    pub col: usize,
}

impl StructuredGrid {
    /// Build from column widths `delr` (ncol), row heights `delc` (nrow), `top` (nrow*ncol)
    /// and `botm` (nlay*nrow*ncol). The layer count comes from the length of `botm`.
    pub fn new(
        delr: Vec<f64>,
        delc: Vec<f64>,
        top: Vec<f64>,
        botm: Vec<f64>,
    ) -> Result<Self, GridError> {
        let ncpl = delr.len() * delc.len();
        if ncpl == 0 {
            return Err(GridError::Shape("delr and delc must not be empty".into()));
        }
        check_len("top", top.len(), ncpl)?;
        let nlay = layers("botm", botm.len(), ncpl)?;
        Ok(StructuredGrid {
            delr,
            delc,
            top,
            botm,
            idomain: None,
            nlay,
            georef: Georef::default(),
        })
    }

    /// Attach an idomain array (nlay*nrow*ncol).
    pub fn with_idomain(mut self, idomain: Vec<i64>) -> Result<Self, GridError> {
        check_len("idomain", idomain.len(), self.nnodes())?;
        self.idomain = Some(idomain);
        Ok(self)
    }

    /// Place the grid in the world: lower-left corner offset and rotation in degrees.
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
    /// Number of rows.
    pub fn nrow(&self) -> usize {
        self.delc.len()
    }
    /// Number of columns.
    pub fn ncol(&self) -> usize {
        self.delr.len()
    }
    /// Cells per layer.
    pub fn ncpl(&self) -> usize {
        self.nrow() * self.ncol()
    }
    /// Cells in the grid.
    pub fn nnodes(&self) -> usize {
        self.nlay * self.ncpl()
    }
    /// `(nlay, nrow, ncol)`.
    pub fn shape(&self) -> (usize, usize, usize) {
        (self.nlay, self.nrow(), self.ncol())
    }
    /// Column widths.
    pub fn delr(&self) -> &[f64] {
        &self.delr
    }
    /// Row heights.
    pub fn delc(&self) -> &[f64] {
        &self.delc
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

    /// Cell edges in model coordinates: x (ncol+1, west to east), y (nrow+1, north to south).
    pub fn xyedges(&self) -> (Vec<f64>, Vec<f64>) {
        let mut xe = vec![0.0];
        xe.extend(cumsum(&self.delr));
        let ly = pairwise_sum(&self.delc);
        let mut ye = vec![ly];
        ye.extend(cumsum(&self.delc).iter().map(|c| ly - c));
        (xe, ye)
    }

    /// Cell centres in model coordinates: x per column, y per row.
    pub fn xycenters(&self) -> (Vec<f64>, Vec<f64>) {
        let xc = cumsum(&self.delr)
            .iter()
            .zip(&self.delr)
            .map(|(c, d)| c - 0.5 * d)
            .collect();
        let ly = pairwise_sum(&self.delc);
        let yc = cumsum(&self.delc)
            .iter()
            .zip(&self.delc)
            .map(|(c, d)| ly - (c - 0.5 * d))
            .collect();
        (xc, yc)
    }

    /// Real-world x and y of every cell centre, row by row (nrow*ncol each).
    pub fn xycellcenters(&self) -> (Vec<f64>, Vec<f64>) {
        let (xc, yc) = self.xycenters();
        let mut xs = Vec::with_capacity(self.ncpl());
        let mut ys = Vec::with_capacity(self.ncpl());
        for y in &yc {
            for x in &xc {
                let (wx, wy) = self.world(*x, *y);
                xs.push(wx);
                ys.push(wy);
            }
        }
        (xs, ys)
    }

    /// Mid-cell elevation of every cell (nlay*nrow*ncol).
    pub fn zcellcenters(&self) -> Vec<f64> {
        let tb = self.top_botm();
        let n = self.ncpl();
        (0..self.nnodes())
            .map(|i| (tb[i] + tb[i + n]) / 2.0)
            .collect()
    }

    /// Real-world x and y of every cell corner, (nrow+1)*(ncol+1) each, row by row.
    pub fn xyvertices(&self) -> (Vec<f64>, Vec<f64>) {
        let (xe, ye) = self.xyedges();
        let mut xs = Vec::with_capacity(xe.len() * ye.len());
        let mut ys = Vec::with_capacity(xe.len() * ye.len());
        for y in &ye {
            for x in &xe {
                let (wx, wy) = self.georef.to_world(*x, *y);
                xs.push(wx);
                ys.push(wy);
            }
        }
        (xs, ys)
    }

    /// Corners of cell `(row, col)` in FloPy's `get_cell_vertices` order: NW, NE, SE, SW.
    pub fn cell_vertices(&self, row: usize, col: usize) -> Vec<Xy> {
        let (xv, yv) = self.xyvertices();
        let w = self.ncol() + 1;
        [
            (row, col),
            (row, col + 1),
            (row + 1, col + 1),
            (row + 1, col),
        ]
        .iter()
        .map(|(i, j)| [xv[i * w + j], yv[i * w + j]])
        .collect()
    }

    /// Corner numbers of every cell (as FloPy `iverts`), counting corners row by row.
    pub fn iverts(&self) -> Vec<[usize; 4]> {
        let w = self.ncol() + 1;
        (0..self.nrow())
            .flat_map(|i| (0..self.ncol()).map(move |j| (i, j)))
            .map(|(i, j)| {
                [
                    i * w + j,
                    i * w + j + 1,
                    (i + 1) * w + j + 1,
                    (i + 1) * w + j,
                ]
            })
            .collect()
    }

    /// `[xmin, xmax, ymin, ymax]` of the real-world corners.
    pub fn extent(&self) -> [f64; 4] {
        let (xv, yv) = self.xyvertices();
        super::extent_of(&xv, &yv)
    }

    /// Top followed by every layer bottom ((nlay+1)*nrow*ncol).
    pub fn top_botm(&self) -> Vec<f64> {
        let mut v = self.top.clone();
        v.extend(&self.botm);
        v
    }

    /// Thickness of every cell (top minus bottom).
    pub fn cell_thickness(&self) -> Vec<f64> {
        super::thickness(&self.top_botm(), self.ncpl())
    }

    /// Plan area of every cell of one layer, from its real-world corners.
    pub fn area(&self) -> Vec<f64> {
        let (xv, yv) = self.xyvertices();
        let w = self.ncol() + 1;
        let mut out = Vec::with_capacity(self.ncpl());
        for i in 0..self.nrow() {
            for j in 0..self.ncol() {
                let k = [
                    i * w + j,
                    (i + 1) * w + j,
                    (i + 1) * w + j + 1,
                    i * w + j + 1,
                ];
                let xs = [xv[k[0]], xv[k[1]], xv[k[2]], xv[k[3]], xv[k[0]]];
                let ys = [yv[k[0]], yv[k[1]], yv[k[2]], yv[k[3]], yv[k[0]]];
                out.push(shoelace(&xs, &ys));
            }
        }
        out
    }

    /// Row and column holding the real-world point `(x, y)`, or `None` outside the grid.
    /// On an edge the lower row or column wins; the west and north edges are outside.
    pub fn intersect(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let (lx, ly) = self.georef.to_local(x, y);
        self.intersect_local(lx, ly)
    }

    /// As [`intersect`](Self::intersect) for a point already in model coordinates.
    pub fn intersect_local(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let (xe, ye) = self.xyedges();
        if xe.iter().all(|e| x > *e) || ye.iter().all(|e| y < *e) {
            return None;
        }
        let col = xe.iter().rposition(|e| x > *e)?;
        let row = ye.iter().rposition(|e| y < *e)?;
        Some((row, col))
    }

    /// Layer, row and column of a real-world point. The layer is `None` when `z` is above
    /// the top or below the bottom; a shared face goes to the upper layer.
    pub fn intersect_z(&self, x: f64, y: f64, z: f64) -> Option<Lrc> {
        let (row, col) = self.intersect(x, y)?;
        let tb = self.top_botm();
        let k = row * self.ncol() + col;
        let n = self.ncpl();
        let layer = (0..self.nlay).find(|l| tb[l * n + k] >= z && z >= tb[(l + 1) * n + k]);
        Some(Lrc { layer, row, col })
    }

    /// Layer, row and column of a zero-based node number.
    pub fn get_lrc(&self, node: usize) -> (usize, usize, usize) {
        let n = self.ncpl();
        (node / n, (node % n) / self.ncol(), node % self.ncol())
    }

    /// Zero-based node number of a layer, row and column.
    pub fn get_node(&self, layer: usize, row: usize, col: usize) -> usize {
        (layer * self.nrow() + row) * self.ncol() + col
    }

    fn world(&self, x: f64, y: f64) -> (f64, f64) {
        if self.georef.is_set() {
            self.georef.to_world(x, y)
        } else {
            (x, y)
        }
    }

    /// Every cell outline in real-world coordinates, NW, NE, SE, SW, for intersection.
    pub(crate) fn cell_polygons(&self) -> Vec<Vec<Xy>> {
        let (xv, yv) = self.xyvertices();
        self.iverts()
            .iter()
            .map(|iv| iv.iter().map(|k| [xv[*k], yv[*k]]).collect())
            .collect()
    }
}
