//! Structured and vertex grids for `flors.StructuredGrid` and `flors.VertexGrid`. Arrays go
//! out flat; the Python classes give them FloPy's shapes.
use flors::grid::{Cell2d, Georef, GridError, StructuredGrid as Sg, VertexGrid as Vg, Xy};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

/// A grid that could not be built becomes ValueError, as FloPy's shape checks raise.
pub fn grid_err(e: GridError) -> PyErr {
    PyValueError::new_err(e.to_string())
}

/// CELL2D rows given as (xc, yc, vertex numbers).
pub fn cells(rows: Vec<(f64, f64, Vec<usize>)>) -> Vec<Cell2d> {
    let cell = |(xc, yc, iverts)| Cell2d { xc, yc, iverts };
    rows.into_iter().map(cell).collect()
}

/// Model to world coordinates (or back, with `inverse`) for many points at once, with
/// FloPy's operation order (`Grid.get_coords` and `Grid.get_local_coords`).
#[pyfunction]
pub fn georef_coords(
    xoff: f64,
    yoff: f64,
    angrot: f64,
    xs: Vec<f64>,
    ys: Vec<f64>,
    inverse: bool,
) -> (Vec<f64>, Vec<f64>) {
    let g = Georef::new(xoff, yoff, angrot);
    let f = |(x, y): (&f64, &f64)| {
        if inverse {
            g.to_local(*x, *y)
        } else {
            g.to_world(*x, *y)
        }
    };
    xs.iter().zip(&ys).map(f).unzip()
}

fn split(v: Vec<Xy>) -> (Vec<f64>, Vec<f64>) {
    v.into_iter().map(|p| (p[0], p[1])).unzip()
}

/// Rows and columns of rectangular cells.
#[pyclass(module = "flors._flors", frozen)]
pub struct StructuredGrid {
    pub(crate) g: Sg,
}

#[pymethods]
impl StructuredGrid {
    /// Build from column widths, row heights, top (nrow*ncol) and botm (nlay*nrow*ncol).
    #[new]
    #[pyo3(signature = (delr, delc, top, botm, idomain=None, xoff=0.0, yoff=0.0, angrot=0.0))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        delr: Vec<f64>,
        delc: Vec<f64>,
        top: Vec<f64>,
        botm: Vec<f64>,
        idomain: Option<Vec<i64>>,
        xoff: f64,
        yoff: f64,
        angrot: f64,
    ) -> PyResult<Self> {
        let mut g = Sg::new(delr, delc, top, botm).map_err(grid_err)?;
        if let Some(d) = idomain {
            g = g.with_idomain(d).map_err(grid_err)?;
        }
        Ok(StructuredGrid {
            g: g.with_georef(xoff, yoff, angrot),
        })
    }

    /// (nlay, nrow, ncol).
    #[getter]
    fn shape(&self) -> (usize, usize, usize) {
        self.g.shape()
    }

    /// Cell edges in model coordinates: x west to east, y north to south.
    fn xyedges(&self) -> (Vec<f64>, Vec<f64>) {
        self.g.xyedges()
    }

    /// Cell centres in model coordinates: x per column, y per row.
    fn xycenters(&self) -> (Vec<f64>, Vec<f64>) {
        self.g.xycenters()
    }

    /// World x and y of every cell centre, row by row.
    fn xycellcenters(&self) -> (Vec<f64>, Vec<f64>) {
        self.g.xycellcenters()
    }

    /// Mid-cell elevation of every cell.
    fn zcellcenters(&self) -> Vec<f64> {
        self.g.zcellcenters()
    }

    /// World x and y of every cell corner, (nrow+1)*(ncol+1) each.
    fn xyvertices(&self) -> (Vec<f64>, Vec<f64>) {
        self.g.xyvertices()
    }

    /// [xmin, xmax, ymin, ymax] of the world corners.
    fn extent(&self) -> [f64; 4] {
        self.g.extent()
    }

    /// Plan area of every cell of one layer.
    fn area(&self) -> Vec<f64> {
        self.g.area()
    }

    /// Thickness of every cell.
    fn cell_thickness(&self) -> Vec<f64> {
        self.g.cell_thickness()
    }

    /// Corner numbers of every cell, counting corners row by row.
    fn iverts(&self) -> Vec<[usize; 4]> {
        self.g.iverts()
    }

    /// (row, col) holding a point, in world coordinates or, with `local`, model ones.
    fn intersect(&self, x: f64, y: f64, local: bool) -> Option<(usize, usize)> {
        if local {
            self.g.intersect_local(x, y)
        } else {
            self.g.intersect(x, y)
        }
    }
}

/// Layers of identical polygon cells.
#[pyclass(module = "flors._flors", frozen)]
pub struct VertexGrid {
    pub(crate) g: Vg,
}

#[pymethods]
impl VertexGrid {
    /// Build from model-coordinate vertices, CELL2D rows (xc, yc, vertex numbers), top
    /// (ncpl) and botm (nlay*ncpl).
    #[new]
    #[pyo3(signature = (vertices, cell2d, top, botm, idomain=None, xoff=0.0, yoff=0.0, angrot=0.0))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        vertices: Vec<Xy>,
        cell2d: Vec<(f64, f64, Vec<usize>)>,
        top: Vec<f64>,
        botm: Vec<f64>,
        idomain: Option<Vec<i64>>,
        xoff: f64,
        yoff: f64,
        angrot: f64,
    ) -> PyResult<Self> {
        let mut g = Vg::new(vertices, cells(cell2d), top, botm).map_err(grid_err)?;
        if let Some(d) = idomain {
            g = g.with_idomain(d).map_err(grid_err)?;
        }
        Ok(VertexGrid {
            g: g.with_georef(xoff, yoff, angrot),
        })
    }

    /// (nlay, ncpl).
    #[getter]
    fn shape(&self) -> (usize, usize) {
        self.g.shape()
    }

    /// World x and y of every vertex.
    fn verts(&self) -> (Vec<f64>, Vec<f64>) {
        split(self.g.verts())
    }

    /// World x and y of every cell centre.
    fn xycellcenters(&self) -> (Vec<f64>, Vec<f64>) {
        self.g.xycellcenters()
    }

    /// Mid-cell elevation of every cell.
    fn zcellcenters(&self) -> Vec<f64> {
        self.g.zcellcenters()
    }

    /// World x and y of the corners of every cell, cell by cell.
    fn xyvertices(&self) -> (Vec<Vec<f64>>, Vec<Vec<f64>>) {
        self.g.xyvertices()
    }

    /// [xmin, xmax, ymin, ymax] of the world corners.
    fn extent(&self) -> [f64; 4] {
        self.g.extent()
    }

    /// Plan area of every cell of one layer.
    fn area(&self) -> Vec<f64> {
        self.g.area()
    }

    /// Thickness of every cell.
    fn cell_thickness(&self) -> Vec<f64> {
        self.g.cell_thickness()
    }

    /// Cell2d number holding a point, in world coordinates or, with `local`, model ones.
    fn intersect(&self, x: f64, y: f64, local: bool) -> Option<usize> {
        if local {
            self.g.intersect_local(x, y)
        } else {
            self.g.intersect(x, y)
        }
    }
}
