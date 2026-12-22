//! Lines against cells. Each result is kept as parameter intervals on the input segments,
//! so pieces of two cells can be compared and subtracted exactly, as FloPy does with
//! shapely when it hands a piece on a shared edge to one cell only.
//!
//! Which side of an edge a piece lies on is decided exactly. Where a piece ends on an edge,
//! the point is placed with the GEOS formula, so lengths agree with shapely even when the
//! line nearly runs along an edge and the crossing point is ill-conditioned.
use super::{bounds, GridIntersect, LineHit};
use crate::grid::convex::convex_parts;
use crate::grid::geom::{geos_intersection, orient, orient_precise, sign, Xy};

/// A place on an input segment: its parameter (for ordering) and its coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mark {
    t: f64,
    p: Xy,
}

/// Part of input segment `seg` between marks `a.t < b.t`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    seg: usize,
    a: Mark,
    b: Mark,
}

struct Cut {
    pieces: Vec<Piece>,
    on_edge: bool,
}

pub(super) fn intersect(gi: &GridIntersect, parts: &[Vec<Xy>], return_all: bool) -> Vec<LineHit> {
    let segs: Vec<[Xy; 2]> = parts
        .iter()
        .flat_map(|p| p.windows(2).map(|w| [w[0], w[1]]))
        .filter(|s| s[0] != s[1])
        .collect();
    let all: Vec<Xy> = parts.concat();
    let mut ids = Vec::new();
    let mut res: Vec<Vec<Piece>> = Vec::new();
    let mut on_edge = Vec::new();
    for c in gi.candidates(bounds(&all)) {
        let cut = clip(&segs, &gi.cells[c]);
        if !cut.pieces.is_empty() {
            ids.push(c);
            res.push(cut.pieces);
            on_edge.push(cut.on_edge);
        }
    }
    if !return_all {
        give_shared_edges_to_lowest(&mut res, &on_edge);
    }
    ids.iter()
        .zip(&res)
        .filter(|(_, p)| !p.is_empty())
        .map(|(c, p)| hit(*c, p))
        .collect()
}

/// FloPy's loop, highest cell first: subtract from a cell its overlap with the first other
/// edge-touching cell that shares a stretch of line with it.
fn give_shared_edges_to_lowest(res: &mut [Vec<Piece>], on_edge: &[bool]) {
    let idxs: Vec<usize> = (0..res.len()).filter(|i| on_edge[*i]).collect();
    for &i in idxs.iter().rev() {
        let first = idxs
            .iter()
            .filter(|j| **j != i)
            .map(|j| overlap(&res[i], &res[*j]))
            .find(|o| !o.is_empty());
        if let Some(o) = first {
            res[i] = difference(&res[i], &o);
        }
    }
}

fn hit(cellid: usize, pieces: &[Piece]) -> LineHit {
    let pieces: Vec<[Xy; 2]> = pieces.iter().map(|p| [p.a.p, p.b.p]).collect();
    let length = pieces
        .iter()
        .map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1]))
        .sum();
    LineHit {
        cellid,
        length,
        pieces,
    }
}

fn project(s: [Xy; 2], p: Xy) -> f64 {
    let (dx, dy) = (s[1][0] - s[0][0], s[1][1] - s[0][1]);
    ((p[0] - s[0][0]) * dx + (p[1] - s[0][1]) * dy) / (dx * dx + dy * dy)
}

/// The mark for a cell vertex lying on segment `s`, clipped to the segment ends.
fn vertex_mark(s: [Xy; 2], v: Xy) -> Mark {
    let t = project(s, v);
    if t <= 0.0 {
        Mark { t: 0.0, p: s[0] }
    } else if t >= 1.0 {
        Mark { t: 1.0, p: s[1] }
    } else {
        Mark { t, p: v }
    }
}

/// Where segment `s` meets edge `p -> q`, if it does at one point (GEOS `LineIntersector`).
fn crossing(s: [Xy; 2], p: Xy, q: Xy, op: i32, oq: i32) -> Option<Mark> {
    let (oa, ob) = (orient_precise(p, q, s[0]), orient_precise(p, q, s[1]));
    if sign(oa) * sign(ob) > 0 {
        return None;
    }
    Some(if s[0] == p || s[0] == q || oa == 0.0 {
        Mark { t: 0.0, p: s[0] }
    } else if s[1] == p || s[1] == q || ob == 0.0 {
        Mark { t: 1.0, p: s[1] }
    } else if op == 0 {
        vertex_mark(s, p)
    } else if oq == 0 {
        vertex_mark(s, q)
    } else {
        let t = (oa / (oa - ob)).clamp(0.0, 1.0);
        Mark {
            t,
            p: geos_intersection(s[0], s[1], p, q),
        }
    })
}

/// Pieces of every segment that lie inside or on the closed cell, and whether any piece
/// runs along the cell outline (FloPy's boundary check).
fn clip(segs: &[[Xy; 2]], ring: &[Xy]) -> Cut {
    let n = ring.len();
    let parts = convex_parts(ring);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut on_edge = false;
    for (k, s) in segs.iter().enumerate() {
        let mut marks = vec![Mark { t: 0.0, p: s[0] }, Mark { t: 1.0, p: s[1] }];
        let mut along: Vec<(f64, f64)> = Vec::new();
        for i in 0..n {
            let (p, q) = (ring[i], ring[(i + 1) % n]);
            let (op, oq) = (sign(orient(s[0], s[1], p)), sign(orient(s[0], s[1], q)));
            if op == 0 && oq == 0 {
                let (mp, mq) = (vertex_mark(*s, p), vertex_mark(*s, q));
                if mp.t != mq.t {
                    along.push((mp.t.min(mq.t), mp.t.max(mq.t)));
                    marks.extend([mp, mq]);
                }
            } else if op * oq <= 0 {
                marks.extend(crossing(*s, p, q, op, oq));
            }
        }
        marks.sort_by(|a, b| a.t.total_cmp(&b.t));
        marks.dedup_by(|b, a| a.t == b.t);
        // Orientation is affine along the segment, so the side of every convex-part edge at
        // any parameter follows from its two end values. Testing a rounded midpoint instead
        // misjudges pieces that hug an edge closer than the rounding of the point.
        let sides: Vec<Vec<(f64, f64)>> = parts
            .iter()
            .map(|part| {
                let m = part.len();
                (0..m)
                    .map(|i| {
                        let (a, b) = (part[i], part[(i + 1) % m]);
                        (orient_precise(a, b, s[0]), orient_precise(a, b, s[1]))
                    })
                    .collect()
            })
            .collect();
        let inside = |t: f64| {
            sides
                .iter()
                .any(|part| part.iter().all(|(fa, fb)| fa + t * (fb - fa) >= 0.0))
        };
        for w in marks.windows(2) {
            let tm = 0.5 * (w[0].t + w[1].t);
            let edge = along.iter().any(|(lo, hi)| *lo <= tm && tm <= *hi);
            if edge || inside(tm) {
                on_edge |= edge;
                push(
                    &mut pieces,
                    Piece {
                        seg: k,
                        a: w[0],
                        b: w[1],
                    },
                );
            }
        }
    }
    Cut { pieces, on_edge }
}

/// Append, joining with the previous piece when they touch on the same segment.
fn push(v: &mut Vec<Piece>, p: Piece) {
    match v.last_mut() {
        Some(l) if l.seg == p.seg && l.b.t == p.a.t => l.b = p.b,
        _ => v.push(p),
    }
}

fn later(x: Mark, y: Mark) -> Mark {
    if y.t > x.t {
        y
    } else {
        x
    }
}

fn earlier(x: Mark, y: Mark) -> Mark {
    if y.t < x.t {
        y
    } else {
        x
    }
}

fn overlap(a: &[Piece], b: &[Piece]) -> Vec<Piece> {
    let mut out = Vec::new();
    for x in a {
        for y in b.iter().filter(|y| y.seg == x.seg) {
            let (s, e) = (later(x.a, y.a), earlier(x.b, y.b));
            if e.t > s.t {
                out.push(Piece {
                    seg: x.seg,
                    a: s,
                    b: e,
                });
            }
        }
    }
    out
}

fn difference(a: &[Piece], b: &[Piece]) -> Vec<Piece> {
    let mut out = Vec::new();
    for x in a {
        let mut left = vec![*x];
        for y in b.iter().filter(|y| y.seg == x.seg) {
            left = left
                .into_iter()
                .flat_map(|l| {
                    let before = Piece {
                        b: earlier(l.b, y.a),
                        ..l
                    };
                    let after = Piece {
                        a: later(l.a, y.b),
                        ..l
                    };
                    [before, after].into_iter().filter(|k| k.b.t > k.a.t)
                })
                .collect();
        }
        out.extend(left);
    }
    out
}
