//! Polygons against cells, by area.
//!
//! A cell is split into convex parts (itself when convex, else ear-clipped triangles) and
//! every ring of the polygon is clipped against each part with Sutherland-Hodgman. Clipping
//! a ring against a convex part keeps its signed area exact even when the ring is not
//! convex, so shell area minus hole area is the area FloPy gets from shapely.
use super::{bounds, AreaHit, GridIntersect, PolygonShape};
use crate::grid::convex::{ccw, convex_parts};
use crate::grid::geom::{orient_precise, signed_area, Xy};

pub(super) fn intersect(
    gi: &GridIntersect,
    parts: &[PolygonShape],
    min_area_fraction: Option<f64>,
) -> Vec<AreaHit> {
    let mut rings: Vec<(Vec<Xy>, f64)> = Vec::new();
    for p in parts {
        rings.push((ccw(&p.shell), 1.0));
        rings.extend(p.holes.iter().map(|h| (ccw(h), -1.0)));
    }
    let shells: Vec<Xy> = parts.iter().flat_map(|p| p.shell.clone()).collect();
    let mut out = Vec::new();
    for c in gi.candidates(bounds(&shells)) {
        let cell = &gi.cells[c];
        let pieces = convex_parts(cell);
        let area: f64 = rings
            .iter()
            .map(|(r, s)| s * pieces.iter().map(|p| signed_area(&clip(r, p))).sum::<f64>())
            .sum();
        if area <= rounding_noise(cell) {
            continue;
        }
        if let Some(f) = min_area_fraction {
            if f > 0.0 && area / signed_area(&ccw(cell)) < f {
                continue;
            }
        }
        out.push(AreaHit { cellid: c, area });
    }
    out
}

/// Area left over by rounding alone, e.g. a cell inside a hole, where shell area minus
/// hole area is not exactly zero: crossing points carry an error of a few ulps of the
/// coordinates, so the area error is about that times the cell perimeter.
fn rounding_noise(cell: &[Xy]) -> f64 {
    let n = cell.len();
    let mag = cell
        .iter()
        .fold(0.0f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
    let perimeter: f64 = (0..n)
        .map(|i| {
            let (a, b) = (cell[i], cell[(i + 1) % n]);
            (b[0] - a[0]).hypot(b[1] - a[1])
        })
        .sum();
    64.0 * f64::EPSILON * mag * perimeter
}

/// Sutherland-Hodgman: the part of `subject` left of every edge of the convex `clip`.
fn clip(subject: &[Xy], clip: &[Xy]) -> Vec<Xy> {
    let mut out = subject.to_vec();
    let m = clip.len();
    for i in 0..m {
        if out.is_empty() {
            break;
        }
        let (a, b) = (clip[i], clip[(i + 1) % m]);
        let input = std::mem::take(&mut out);
        let k = input.len();
        for j in 0..k {
            let (prev, cur) = (input[(j + k - 1) % k], input[j]);
            let (dp, dc) = (orient_precise(a, b, prev), orient_precise(a, b, cur));
            if dc >= 0.0 {
                if dp < 0.0 {
                    out.push(cross(prev, cur, dp, dc));
                }
                out.push(cur);
            } else if dp >= 0.0 {
                out.push(cross(prev, cur, dp, dc));
            }
        }
    }
    out
}

fn cross(p: Xy, q: Xy, dp: f64, dq: f64) -> Xy {
    let t = dp / (dp - dq);
    [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]
}
