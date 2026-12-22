//! Points, lines and polygons against grid cells, as FloPy's `GridIntersect` (shapely
//! method, real-world coordinates).
//!
//! Results come in cell-id order. A point or line piece on an edge shared by two cells goes
//! to the lower cell id unless `return_all` is set, which is FloPy's default behaviour.
mod lines;
mod polygons;

use super::geom::{locate, open_ring, Location, Xy};
use super::{StructuredGrid, UnstructuredGrid, VertexGrid};

/// Cells of a grid as real-world outlines, ready to intersect shapes with.
#[derive(Debug, Clone)]
pub struct GridIntersect {
    cells: Vec<Vec<Xy>>,
    bbox: Vec<[f64; 4]>,
    ncol: Option<usize>,
    surfaces: Option<(Vec<f64>, usize)>,
}

/// Points of a shape that fall in one cell.
#[derive(Debug, Clone, PartialEq)]
pub struct PointHit {
    pub cellid: usize,
    pub points: Vec<Xy>,
}

/// The part of a line inside one cell: its length and its pieces.
#[derive(Debug, Clone, PartialEq)]
pub struct LineHit {
    pub cellid: usize,
    pub length: f64,
    pub pieces: Vec<[Xy; 2]>,
}

/// The part of a polygon inside one cell, by area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaHit {
    pub cellid: usize,
    pub area: f64,
}

/// A polygon: outer ring and holes, each given with or without the closing vertex.
#[derive(Debug, Clone, PartialEq)]
pub struct PolygonShape {
    pub shell: Vec<Xy>,
    pub holes: Vec<Vec<Xy>>,
}

impl GridIntersect {
    /// Cells of one layer of a structured grid; cell ids run row by row.
    pub fn structured(g: &StructuredGrid) -> Self {
        let mut gi = Self::from_polygons(g.cell_polygons());
        gi.ncol = Some(g.ncol());
        gi.surfaces = Some((g.top_botm(), g.ncpl()));
        gi
    }

    /// Cells of one layer of a vertex grid; cell ids are cell2d numbers.
    pub fn vertex(g: &VertexGrid) -> Self {
        let mut gi = Self::from_polygons(g.cell_polygons());
        gi.surfaces = Some((g.top_botm(), g.ncpl()));
        gi
    }

    /// Cells of an unstructured grid, one per cell2d entry (FloPy calls this experimental).
    pub fn unstructured(g: &UnstructuredGrid) -> Self {
        Self::from_polygons(g.cell_polygons())
    }

    /// Any set of cell outlines; cell ids are positions in `cells`.
    pub fn from_polygons(cells: Vec<Vec<Xy>>) -> Self {
        let cells: Vec<Vec<Xy>> = cells.iter().map(|c| open_ring(c)).collect();
        let bbox = cells.iter().map(|c| bounds(c)).collect();
        GridIntersect {
            cells,
            bbox,
            ncol: None,
            surfaces: None,
        }
    }

    /// Number of cells.
    pub fn ncells(&self) -> usize {
        self.cells.len()
    }

    /// Outline of one cell.
    pub fn cell(&self, cellid: usize) -> &[Xy] {
        &self.cells[cellid]
    }

    /// Row and column of a structured cell id; `None` for other grids.
    pub fn row_col(&self, cellid: usize) -> Option<(usize, usize)> {
        self.ncol.map(|n| (cellid / n, cellid % n))
    }

    /// Cells whose bounding box meets `b`, in id order: the STR-tree query of FloPy.
    fn candidates(&self, b: [f64; 4]) -> impl Iterator<Item = usize> + '_ {
        (0..self.cells.len()).filter(move |c| {
            let q = self.bbox[*c];
            q[0] <= b[1] && b[0] <= q[1] && q[2] <= b[3] && b[2] <= q[3]
        })
    }

    /// Intersect a point or multipoint (FloPy `intersect` on points). Each point goes to the
    /// lowest cell id holding it, or to every such cell when `return_all` is set.
    pub fn points(&self, pts: &[Xy], return_all: bool) -> Vec<PointHit> {
        let mut seen: Vec<Xy> = Vec::new();
        let mut out = Vec::new();
        for c in self.candidates(bounds(pts)) {
            let inside: Vec<Xy> = pts
                .iter()
                .copied()
                .filter(|p| locate(*p, &self.cells[c]) != Location::Outside)
                .collect();
            let mut keep = Vec::new();
            for p in inside {
                if return_all || !seen.contains(&p) {
                    keep.push(p);
                }
                seen.push(p);
            }
            if !keep.is_empty() {
                out.push(PointHit {
                    cellid: c,
                    points: keep,
                });
            }
        }
        out
    }

    /// Lowest cell id holding each point, `None` outside (FloPy `points_to_cellids`).
    pub fn points_to_cellids(&self, pts: &[Xy]) -> Vec<Option<usize>> {
        pts.iter()
            .map(|p| {
                self.candidates([p[0], p[0], p[1], p[1]])
                    .find(|c| locate(*p, &self.cells[*c]) != Location::Outside)
            })
            .collect()
    }

    /// Cell id and layer of each `[x, y, z]` point (FloPy `points_to_cellids` with
    /// `handle_z`). A point on a layer face goes to the lower layer; a point on the bottom
    /// of the grid or above its top has no layer. Layers need a structured or vertex grid.
    pub fn points_to_cellids_z(&self, pts: &[[f64; 3]]) -> Vec<(Option<usize>, Option<usize>)> {
        let xy: Vec<Xy> = pts.iter().map(|p| [p[0], p[1]]).collect();
        let cells = self.points_to_cellids(&xy);
        cells
            .iter()
            .zip(pts)
            .map(|(c, p)| (*c, c.and_then(|c| self.layer_from_z(c, p[2]))))
            .collect()
    }

    fn layer_from_z(&self, cellid: usize, z: f64) -> Option<usize> {
        let (tb, ncpl) = self.surfaces.as_ref()?;
        let below: Vec<bool> = (0..tb.len() / ncpl)
            .map(|k| tb[k * ncpl + cellid] < z)
            .collect();
        if below.iter().all(|b| *b) || !below.iter().any(|b| *b) {
            return None;
        }
        below.iter().position(|b| *b).map(|k| k - 1)
    }

    /// Intersect a line or multiline (each part a list of vertices) with the cells, giving
    /// the length inside each cell. A piece along a shared edge goes to the lowest cell id
    /// unless `return_all` is set.
    pub fn lines(&self, parts: &[Vec<Xy>], return_all: bool) -> Vec<LineHit> {
        lines::intersect(self, parts, return_all)
    }

    /// Intersect a polygon or multipolygon with the cells, giving the area inside each cell.
    /// With `min_area_fraction`, cells covered less than that fraction are left out. Each
    /// cell gets its own area; FloPy 3.12.0 instead gives every cell whose overlap is a
    /// mixed geometry collection the sum of all such cells.
    pub fn polygons(&self, parts: &[PolygonShape], min_area_fraction: Option<f64>) -> Vec<AreaHit> {
        polygons::intersect(self, parts, min_area_fraction)
    }
}

fn bounds(pts: &[Xy]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in pts {
        b = [
            b[0].min(p[0]),
            b[1].max(p[0]),
            b[2].min(p[1]),
            b[3].max(p[1]),
        ];
    }
    b
}
