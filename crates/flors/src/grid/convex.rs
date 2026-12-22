//! Splitting a cell outline into convex parts, which line and polygon clipping rely on.
use super::geom::{open_ring, orient, sign, signed_area, Xy};

/// Open ring, counterclockwise.
pub(crate) fn ccw(r: &[Xy]) -> Vec<Xy> {
    let mut v = open_ring(r);
    if signed_area(&v) < 0.0 {
        v.reverse();
    }
    v
}

/// Remove vertices that sit exactly on the line through their neighbours.
fn drop_collinear(mut v: Vec<Xy>) -> Vec<Xy> {
    let mut i = 0;
    while v.len() > 3 && i < v.len() {
        let n = v.len();
        let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
        if sign(orient(a, b, c)) == 0 {
            v.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    v
}

/// The cell itself (counterclockwise) when convex, otherwise its ear-clipped triangles.
pub(crate) fn convex_parts(cell: &[Xy]) -> Vec<Vec<Xy>> {
    let v = drop_collinear(ccw(cell));
    let n = v.len();
    let turn = |i: usize| sign(orient(v[(i + n - 1) % n], v[i], v[(i + 1) % n]));
    if (0..n).all(|i| turn(i) > 0) {
        return vec![v];
    }
    triangulate(v)
}

fn triangulate(mut v: Vec<Xy>) -> Vec<Vec<Xy>> {
    let mut tris = Vec::new();
    while v.len() > 3 {
        let n = v.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
            sign(orient(a, b, c)) > 0
                && v.iter()
                    .all(|p| *p == a || *p == b || *p == c || !in_triangle(*p, a, b, c))
        });
        let Some(i) = ear else { break };
        tris.push(vec![v[(i + n - 1) % n], v[i], v[(i + 1) % n]]);
        v.remove(i);
    }
    tris.push(v);
    tris
}

fn in_triangle(p: Xy, a: Xy, b: Xy, c: Xy) -> bool {
    sign(orient(a, b, p)) >= 0 && sign(orient(b, c, p)) >= 0 && sign(orient(c, a, p)) >= 0
}
