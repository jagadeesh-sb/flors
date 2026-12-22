//! Points, lines and polygons against grid cells for `flors.GridIntersect`.
use crate::grid::{StructuredGrid, VertexGrid};
use crate::ugrid::UnstructuredGrid;
use flors::grid::{GridIntersect as Gi, PolygonShape, Xy};
use pyo3::prelude::*;

/// One line hit: cell id, length inside the cell, and the pieces making it up.
type LineHit = (usize, f64, Vec<[Xy; 2]>);

/// Cells of a grid as world outlines, ready to intersect shapes with.
#[pyclass(module = "flors._flors", frozen)]
pub struct GridIntersect {
    gi: Gi,
}

#[pymethods]
impl GridIntersect {
    /// Cells of one layer of a structured grid; ids run row by row.
    #[staticmethod]
    fn structured(g: PyRef<'_, StructuredGrid>) -> Self {
        GridIntersect {
            gi: Gi::structured(&g.g),
        }
    }

    /// Cells of one layer of a vertex grid; ids are cell2d numbers.
    #[staticmethod]
    fn vertex(g: PyRef<'_, VertexGrid>) -> Self {
        GridIntersect {
            gi: Gi::vertex(&g.g),
        }
    }

    /// Cells of an unstructured grid, one per cell2d entry.
    #[staticmethod]
    fn unstructured(g: PyRef<'_, UnstructuredGrid>) -> Self {
        GridIntersect {
            gi: Gi::unstructured(&g.g),
        }
    }

    /// Number of cells.
    #[getter]
    fn ncells(&self) -> usize {
        self.gi.ncells()
    }

    /// Points by cell: (cell id, the points in it), lowest cell id first.
    fn points(&self, pts: Vec<Xy>, return_all: bool) -> Vec<(usize, Vec<Xy>)> {
        let hits = self.gi.points(&pts, return_all).into_iter();
        hits.map(|h| (h.cellid, h.points)).collect()
    }

    /// Lowest cell id holding each point, None outside.
    fn points_to_cellids(&self, pts: Vec<Xy>) -> Vec<Option<usize>> {
        self.gi.points_to_cellids(&pts)
    }

    /// Cell id and layer of each (x, y, z) point.
    fn points_to_cellids_z(&self, pts: Vec<[f64; 3]>) -> Vec<(Option<usize>, Option<usize>)> {
        self.gi.points_to_cellids_z(&pts)
    }

    /// Line parts by cell: (cell id, length, pieces).
    fn lines(&self, parts: Vec<Vec<Xy>>, return_all: bool) -> Vec<LineHit> {
        let hits = self.gi.lines(&parts, return_all).into_iter();
        hits.map(|h| (h.cellid, h.length, h.pieces)).collect()
    }

    /// Polygon area by cell for (shell, holes) parts.
    #[pyo3(signature = (parts, min_area_fraction=None))]
    fn polygons(
        &self,
        parts: Vec<(Vec<Xy>, Vec<Vec<Xy>>)>,
        min_area_fraction: Option<f64>,
    ) -> Vec<(usize, f64)> {
        let shapes: Vec<PolygonShape> = parts
            .into_iter()
            .map(|(shell, holes)| PolygonShape { shell, holes })
            .collect();
        let hits = self.gi.polygons(&shapes, min_area_fraction).into_iter();
        hits.map(|h| (h.cellid, h.area)).collect()
    }
}
