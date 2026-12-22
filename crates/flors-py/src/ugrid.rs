//! Unstructured grids for `flors.UnstructuredGrid`.
use crate::grid::{cells, grid_err};
use flors::grid::{UnstructuredGrid as Ug, Xy};
use pyo3::prelude::*;

/// DISU connection arrays: iac per node, then ja and ihc per connection.
type Connections = (Vec<usize>, Vec<usize>, Vec<i64>);

/// Cells numbered one by one, with one plan for all layers or one entry per node.
#[pyclass(module = "flors._flors", frozen)]
pub struct UnstructuredGrid {
    pub(crate) g: Ug,
}

#[pymethods]
impl UnstructuredGrid {
    /// Build from model-coordinate vertices, CELL2D rows (xc, yc, vertex numbers), per-node
    /// top and botm, cells per layer and optional connections.
    #[new]
    #[pyo3(signature = (vertices, cell2d, top, botm, ncpl=None, connections=None, xoff=0.0, yoff=0.0, angrot=0.0))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        vertices: Vec<Xy>,
        cell2d: Vec<(f64, f64, Vec<usize>)>,
        top: Vec<f64>,
        botm: Vec<f64>,
        ncpl: Option<Vec<usize>>,
        connections: Option<Connections>,
        xoff: f64,
        yoff: f64,
        angrot: f64,
    ) -> PyResult<Self> {
        let mut g = Ug::new(vertices, cells(cell2d), top, botm, ncpl).map_err(grid_err)?;
        if let Some((iac, ja, ihc)) = connections {
            g = g.with_connections(iac, ja, ihc).map_err(grid_err)?;
        }
        Ok(UnstructuredGrid {
            g: g.with_georef(xoff, yoff, angrot),
        })
    }

    /// Cells in each layer.
    #[getter]
    fn ncpl(&self) -> Vec<usize> {
        self.g.ncpl().to_vec()
    }

    /// True when each node has its own cell2d entry.
    #[getter]
    fn grid_varies_by_layer(&self) -> bool {
        self.g.grid_varies_by_layer()
    }

    /// World x and y of every cell2d centre.
    fn xycellcenters(&self) -> (Vec<f64>, Vec<f64>) {
        self.g.xycellcenters()
    }

    /// Mid-cell elevation of every node.
    fn zcellcenters(&self) -> Vec<f64> {
        self.g.zcellcenters()
    }

    /// World x and y of the corners of every cell2d entry.
    fn xyvertices(&self) -> (Vec<Vec<f64>>, Vec<Vec<f64>>) {
        self.g.xyvertices()
    }

    /// [xmin, xmax, ymin, ymax] of the world corners.
    fn extent(&self) -> [f64; 4] {
        self.g.extent()
    }

    /// Plan area of every node.
    fn area(&self) -> Vec<f64> {
        self.g.area()
    }

    /// Thickness of every node.
    fn cell_thickness(&self) -> Vec<f64> {
        self.g.cell_thickness()
    }

    /// First node and one past the last node of a layer.
    fn get_layer_node_range(&self, layer: usize) -> (usize, usize) {
        self.g.get_layer_node_range(layer)
    }

    /// Cell2d entry holding a point, in world coordinates or, with `local`, model ones.
    fn intersect(&self, x: f64, y: f64, local: bool) -> Option<usize> {
        if local {
            self.g.intersect_local(x, y)
        } else {
            self.g.intersect(x, y)
        }
    }

    /// Node holding the world point (x, y, z).
    fn intersect_z(&self, x: f64, y: f64, z: f64) -> Option<usize> {
        self.g.intersect_z(x, y, z)
    }
}
