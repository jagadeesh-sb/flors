//! Plane geometry with exact predicates.
//!
//! Shapely (GEOS) decides "left, right or on the line" exactly. Cell ids for points on cell
//! edges depend on that decision, so the orientation test here is exact too: a fast
//! floating-point answer when it is safe, otherwise an error-free expansion sum.

/// A point in the plane, `[x, y]`.
pub type Xy = [f64; 2];

/// Where a point lies relative to a closed ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Location {
    Inside,
    Boundary,
    Outside,
}

fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    (s, (a - (s - bb)) + (b - bb))
}

fn two_product(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    (p, a.mul_add(b, -p))
}

/// Twice the signed area of triangle `a, b, c`: positive when `c` is left of `a -> b`.
/// The sign is exact; the magnitude is a close approximation.
pub fn orient(a: Xy, b: Xy, c: Xy) -> f64 {
    let l = (a[0] - c[0]) * (b[1] - c[1]);
    let r = (a[1] - c[1]) * (b[0] - c[0]);
    let det = l - r;
    // Shewchuk's bound for this expression: beyond it the sign cannot be wrong.
    let bound = 3.330_669_073_875_47e-16 * (l.abs() + r.abs());
    if det.abs() > bound {
        return det;
    }
    orient_exact(a, b, c)
        .iter()
        .rev()
        .copied()
        .find(|v| *v != 0.0)
        .unwrap_or(0.0)
}

/// The exact determinant as a non-overlapping expansion, smallest part first.
fn orient_exact(a: Xy, b: Xy, c: Xy) -> Vec<f64> {
    let acx = two_sum(a[0], -c[0]);
    let bcy = two_sum(b[1], -c[1]);
    let acy = two_sum(a[1], -c[1]);
    let bcx = two_sum(b[0], -c[0]);
    let mut e: Vec<f64> = Vec::with_capacity(48);
    let mut grow = |v: f64| {
        let mut q = v;
        for h in e.iter_mut() {
            let (s, lo) = two_sum(q, *h);
            *h = lo;
            q = s;
        }
        e.push(q);
    };
    for (x, y, sign) in [(acx, bcy, 1.0), (acy, bcx, -1.0)] {
        for u in [x.0, x.1] {
            for v in [y.0, y.1] {
                let (p, lo) = two_product(u, v);
                grow(sign * p);
                grow(sign * lo);
            }
        }
    }
    e
}

/// -1, 0 or 1. `f64::signum` gives 1 for +0.0, which would hide collinear points.
pub fn sign(v: f64) -> i32 {
    if v > 0.0 {
        1
    } else if v < 0.0 {
        -1
    } else {
        0
    }
}

/// Locate `p` against a ring given without its closing vertex, using the ray-crossing rule
/// of GEOS (`RayCrossingCounter`), so boundary points are found exactly as shapely finds them.
pub fn locate(p: Xy, ring: &[Xy]) -> Location {
    let n = ring.len();
    let mut crossings = 0;
    for i in 0..n {
        let (p1, p2) = (ring[i], ring[(i + 1) % n]);
        if p1[0] < p[0] && p2[0] < p[0] {
            continue;
        }
        if p == p2 {
            return Location::Boundary;
        }
        if p1[1] == p[1] && p2[1] == p[1] {
            if p1[0].min(p2[0]) <= p[0] && p[0] <= p1[0].max(p2[0]) {
                return Location::Boundary;
            }
            continue;
        }
        if (p1[1] > p[1] && p2[1] <= p[1]) || (p2[1] > p[1] && p1[1] <= p[1]) {
            let mut o = sign(orient(p1, p2, p));
            if o == 0 {
                return Location::Boundary;
            }
            if p2[1] < p1[1] {
                o = -o;
            }
            if o > 0 {
                crossings += 1;
            }
        }
    }
    if crossings % 2 == 1 {
        Location::Inside
    } else {
        Location::Outside
    }
}

/// Shortest distance from `p` to the segment `a -> b`.
pub fn dist_to_segment(p: Xy, a: Xy, b: Xy) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

/// Signed area of a ring (positive when counterclockwise), shifted to the first vertex the
/// way GEOS does to keep rounding small far from the origin.
pub fn signed_area(ring: &[Xy]) -> f64 {
    let n = ring.len();
    if n < 3 {
        return 0.0;
    }
    let x0 = ring[0][0];
    let mut sum = 0.0;
    for i in 1..n {
        let x = ring[i][0] - x0;
        let y1 = ring[(i + 1) % n][1];
        let y2 = ring[i - 1][1];
        sum += x * (y2 - y1);
    }
    -sum / 2.0
}
