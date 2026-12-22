//! Model grids (structured, vertex, unstructured) and cell intersection, matching FloPy's
//! `flopy.discretization` grids and `flopy.utils.gridintersect.GridIntersect`.
//!
//! Grids are built from plain arrays. Building them from flors packages is not built yet;
//! the loader step will add it.
mod convex;
mod coords;
mod geom;
mod intersect;
mod structured;
mod unstructured;
mod vertex;

pub use coords::{pairwise_sum, Georef};
pub use geom::{locate, orient, Location, Xy};
pub use intersect::{AreaHit, GridIntersect, LineHit, PointHit, PolygonShape};
pub use structured::{Lrc, StructuredGrid};
pub use unstructured::UnstructuredGrid;
pub use vertex::{Cell2d, VertexGrid};

/// Why a grid could not be built.
#[derive(Debug, Clone, PartialEq)]
pub enum GridError {
    /// An array has the wrong length or refers to something that does not exist.
    Shape(String),
}

impl std::fmt::Display for GridError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GridError::Shape(m) => write!(f, "grid shape error: {m}"),
        }
    }
}

impl std::error::Error for GridError {}

fn check_len(name: &str, got: usize, want: usize) -> Result<(), GridError> {
    if got == want {
        Ok(())
    } else {
        Err(GridError::Shape(format!(
            "{name} has {got} values, expected {want}"
        )))
    }
}

fn layers(name: &str, got: usize, ncpl: usize) -> Result<usize, GridError> {
    if got == 0 || !got.is_multiple_of(ncpl) {
        return Err(GridError::Shape(format!(
            "{name} has {got} values, not a whole number of layers of {ncpl} cells"
        )));
    }
    Ok(got / ncpl)
}

fn extent_of(xs: &[f64], ys: &[f64]) -> [f64; 4] {
    let lo = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [lo(xs), hi(xs), lo(ys), hi(ys)]
}

fn thickness(top_botm: &[f64], ncpl: usize) -> Vec<f64> {
    (0..top_botm.len() - ncpl)
        .map(|i| top_botm[i] - top_botm[i + ncpl])
        .collect()
}

/// Matplotlib's `Path.contains_point` with FloPy's radius of 1e-9, as used by the vertex and
/// unstructured `intersect`. Agg strokes the outline with that width, so the cell grows by
/// half of it (5e-10), with mitred corners; points in the grown cell count.
fn contains_mpl(p: Xy, xs: &[f64], ys: &[f64]) -> bool {
    const H: f64 = 0.5e-9;
    let in_box = |v: f64, a: &[f64]| a.iter().any(|q| v <= *q) && a.iter().any(|q| v >= *q);
    if !(in_box(p[0], xs) && in_box(p[1], ys)) {
        return false;
    }
    let ring: Vec<Xy> = xs.iter().zip(ys).map(|(x, y)| [*x, *y]).collect();
    if locate(p, &ring) != Location::Outside {
        return true;
    }
    let n = ring.len();
    if (0..n).any(|i| geom::dist_to_segment(p, ring[i], ring[(i + 1) % n]) <= H) {
        return true;
    }
    // Mitre tips: near a convex corner, within H of both edge lines on their outer side.
    let turn = geom::signed_area(&ring).signum();
    let out = |a: Xy, b: Xy| -turn * orient(a, b, p) / (b[0] - a[0]).hypot(b[1] - a[1]);
    (0..n).any(|i| {
        let (a, v, b) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        let convex = orient(a, v, b) * turn > 0.0;
        let near = (p[0] - v[0]).hypot(p[1] - v[1]) <= 4.0 * H;
        convex && near && out(a, v) <= H && out(v, b) <= H
    })
}
