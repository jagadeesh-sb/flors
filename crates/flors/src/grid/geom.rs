//! Plane geometry with exact predicates.
//!
//! Shapely (GEOS) decides "left, right or on the line" exactly. Cell ids for points on cell
//! edges depend on that decision, so the orientation test here is exact too: a fast
//! floating-point answer when it is safe, otherwise an error-free expansion sum.
//!
//! The segment crossing, the ray-crossing rule and the ring area follow JTS, the library
//! GEOS was ported from, under its Eclipse Distribution License (see NOTICE).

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

/// [`orient`] with an accurate magnitude too, for placing crossings of nearly parallel
/// lines, where the plain floating-point value can be wrong in its leading digits.
pub fn orient_precise(a: Xy, b: Xy, c: Xy) -> f64 {
    orient_exact(a, b, c).iter().sum()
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

/// Crossing point of segments `p1 -> p2` and `q1 -> q2` computed as GEOS does
/// (`Intersection::intersection` about the overlap midpoint, then the envelope check of
/// `LineIntersector`), so a crossing of nearly parallel lines lands where shapely puts it.
pub fn geos_intersection(p1: Xy, p2: Xy, q1: Xy, q2: Xy) -> Xy {
    let mid =
        |a: f64, b: f64, c: f64, d: f64| (a.min(b).max(c.min(d)) + a.max(b).min(c.max(d))) / 2.0;
    let (mx, my) = (
        mid(p1[0], p2[0], q1[0], q2[0]),
        mid(p1[1], p2[1], q1[1], q2[1]),
    );
    let (p1x, p1y, p2x, p2y) = (p1[0] - mx, p1[1] - my, p2[0] - mx, p2[1] - my);
    let (q1x, q1y, q2x, q2y) = (q1[0] - mx, q1[1] - my, q2[0] - mx, q2[1] - my);
    let (px, py, pw) = (p1y - p2y, p2x - p1x, p1x * p2y - p2x * p1y);
    let (qx, qy, qw) = (q1y - q2y, q2x - q1x, q1x * q2y - q2x * q1y);
    let w = px * qy - qx * py;
    let (xi, yi) = ((py * qw - qy * pw) / w, (qx * pw - px * qw) / w);
    let pt = [xi + mx, yi + my];
    let in_env = |a: Xy, b: Xy| {
        a[0].min(b[0]) <= pt[0]
            && pt[0] <= a[0].max(b[0])
            && a[1].min(b[1]) <= pt[1]
            && pt[1] <= a[1].max(b[1])
    };
    if xi.is_finite() && yi.is_finite() && in_env(p1, p2) && in_env(q1, q2) {
        return pt;
    }
    let cands = [(p1, q1, q2), (p2, q1, q2), (q1, p1, p2), (q2, p1, p2)];
    let mut best = (f64::INFINITY, p1);
    for (v, a, b) in cands {
        let d = dist_to_segment(v, a, b);
        if d < best.0 {
            best = (d, v);
        }
    }
    best.1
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

/// Drop a repeated closing vertex and consecutive duplicates, so rings are open and clean.
pub fn open_ring(pts: &[Xy]) -> Vec<Xy> {
    let mut out: Vec<Xy> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last() != Some(p) {
            out.push(*p);
        }
    }
    while out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}
