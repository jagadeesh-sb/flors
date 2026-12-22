"""Build grid and intersection fixtures with FloPy for crates/flors/tests/grids.rs.

Each grid is built in FloPy from plain arrays; its properties, `intersect` answers and
`GridIntersect` (shapely method) answers are saved as JSON, one file per grid, in
crates/flors/tests/fixtures/grids/. NaN becomes null.

Run from the repository root: python scripts/fixtures_grids.py
Checked with FloPy 3.12.0, shapely 2.0.2, numpy 1.26.4.
"""

import json
import math
import warnings
from fractions import Fraction
from pathlib import Path

import flopy
import numpy as np
import shapely
from flopy.discretization import StructuredGrid, UnstructuredGrid, VertexGrid
from flopy.utils.gridintersect import GridIntersect
from shapely.geometry import LineString, MultiLineString, MultiPolygon, Point, Polygon

OUT = Path(__file__).resolve().parent.parent / "crates" / "flors" / "tests" / "fixtures" / "grids"

# Hand-written mixed mesh, 90 x 60: an L-shaped cell, four triangles around (45, 45),
# a square, and a square split along a diagonal. Vertices go clockwise as MODFLOW wants.
MESH_VERTS = [
    (0, 60), (30, 60), (60, 60), (90, 60),
    (0, 30), (30, 30), (60, 30), (90, 30),
    (0, 0), (30, 0), (60, 0), (90, 0),
    (45, 45), (45, 60), (45, 0),
]
MESH_CELLS = [
    [0, 1, 5, 6, 10, 9, 8, 4],
    [1, 2, 12],
    [2, 6, 12],
    [6, 5, 12],
    [5, 1, 12],
    [2, 3, 7, 6],
    [6, 7, 11],
    [6, 11, 10],
]
MESH_CENTRES = [(22.5, 22.5), (45, 55), (55, 45), (45, 35), (35, 45), (75, 45), (80, 20), (70, 10)]
COARSE_CELLS = [[0, 13, 14, 8], [13, 3, 11, 14]]
COARSE_CENTRES = [(22.5, 30), (67.5, 30)]


def clean(o):
    """JSON-ready copy: numpy to Python, NaN to None."""
    if isinstance(o, dict):
        return {k: clean(v) for k, v in o.items()}
    if isinstance(o, (list, tuple, np.ndarray)):
        return [clean(v) for v in o]
    if isinstance(o, (np.integer,)):
        return int(o)
    if isinstance(o, (float, np.floating)):
        return None if math.isnan(o) else float(o)
    return o


def vertices_list(verts):
    return [[i, float(x), float(y)] for i, (x, y) in enumerate(verts)]


def cell2d_list(cells, centres):
    return [[i, c[0], c[1], len(iv), *iv] for i, (iv, c) in enumerate(zip(cells, centres))]


def structured(name, delr, delc, nlay, xoff=0.0, yoff=0.0, angrot=0.0):
    nrow, ncol = len(delc), len(delr)
    rr, cc = np.meshgrid(np.arange(nrow), np.arange(ncol), indexing="ij")
    top = 100.0 + 0.5 * rr - 0.25 * cc
    botm = np.array([top - 10.0 * (k + 1) - 0.1 * k * cc for k in range(nlay)])
    g = StructuredGrid(np.array(delc), np.array(delr), top, botm, np.ones(botm.shape, int),
                       xoff=xoff, yoff=yoff, angrot=angrot)
    inp = {"delr": delr, "delc": delc, "top": top.ravel(), "botm": botm.ravel(),
           "xoff": xoff, "yoff": yoff, "angrot": angrot}
    return name, "structured", g, inp


def vertex(name, nlay, xoff=0.0, yoff=0.0, angrot=0.0):
    ncpl = len(MESH_CELLS)
    top = np.array([50.0 + i for i in range(ncpl)])
    botm = np.array([top - 5.0 * (k + 1) - 0.5 * k * np.arange(ncpl) for k in range(nlay)])
    g = VertexGrid(vertices_list(MESH_VERTS), cell2d_list(MESH_CELLS, MESH_CENTRES), top, botm,
                   xoff=xoff, yoff=yoff, angrot=angrot)
    inp = {"vertices": MESH_VERTS, "cells": MESH_CELLS, "centres": MESH_CENTRES,
           "top": top, "botm": botm.ravel(), "xoff": xoff, "yoff": yoff, "angrot": angrot}
    return name, "vertex", g, inp


def unstructured(name, cells, centres, ncpl, xoff=0.0, yoff=0.0, angrot=0.0):
    nnodes = sum(ncpl)
    top = np.full(nnodes, 40.0)
    for k in range(1, len(ncpl)):
        top[sum(ncpl[:k]):] -= 10.0
    botm = top - 10.0 - 0.25 * np.arange(nnodes)
    iac, ja, ihc = connections(cells, ncpl)
    g = UnstructuredGrid(vertices_list(MESH_VERTS), [list(c) for c in cells],
                         [c[0] for c in centres], [c[1] for c in centres], top, botm,
                         ncpl=ncpl, xoff=xoff, yoff=yoff, angrot=angrot, iac=iac, ja=ja, ihc=ihc)
    inp = {"vertices": MESH_VERTS, "cells": cells, "centres": centres, "ncpl": ncpl,
           "top": top, "botm": botm, "iac": iac, "ja": ja, "ihc": ihc,
           "xoff": xoff, "yoff": yoff, "angrot": angrot}
    return name, "unstructured", g, inp


def connections(cells, ncpl):
    """DISU iac/ja/ihc for cells sharing an edge, and the cell below when plans repeat."""
    n2 = len(cells)
    edges = [{frozenset((c[i], c[(i + 1) % len(c)])) for i in range(len(c))} for c in cells]
    nn = sum(ncpl)
    iac, ja, ihc = [], [], []
    for n in range(nn):
        c = n % n2 if n2 != nn else n
        lay = n // n2 if n2 != nn else 0
        conn = [(n, 1)]
        if n2 != nn:
            conn += [(lay * n2 + o, 1) for o in range(n2) if o != c and edges[c] & edges[o]]
            conn += [(m, 0) for m in (n - n2, n + n2) if 0 <= m < nn]
        else:
            conn += [(o, 1) for o in range(nn) if o != n and edges[c] & edges[o]]
        iac.append(len(conn))
        ja += [m for m, _ in conn]
        ihc += [h for _, h in conn]
    return iac, ja, ihc


def props(g):
    p = {"nlay": g.nlay, "ncpl": g.ncpl, "nnodes": g.nnodes, "shape": list(g.shape),
         "extent": list(g.extent), "xcellcenters": np.ravel(g.xcellcenters),
         "ycellcenters": np.ravel(g.ycellcenters), "area": g.area,
         "cell_thickness": np.ravel(g.cell_thickness), "top_botm": np.ravel(g.top_botm)}
    if g.grid_type == "structured":
        p["xvertices"] = np.ravel(g.xvertices)
        p["yvertices"] = np.ravel(g.yvertices)
        p["zcellcenters"] = np.ravel(g.zcellcenters)
    else:
        p["xvertices"] = [list(map(float, v)) for v in g.xvertices]
        p["yvertices"] = [list(map(float, v)) for v in g.yvertices]
        p["zcellcenters"] = np.ravel(g.zcellcenters)
    return p


def to_world(g, x, y):
    wx, wy = g.get_coords(np.array([float(x)]), np.array([float(y)]))
    return float(wx[0]), float(wy[0])


def local_points(g):
    """Model-coordinate points: centres, corners, edge midpoints and points outside."""
    xmin, xmax, ymin, ymax = 0.0, None, 0.0, None
    if g.grid_type == "structured":
        xe, ye = g.xyedges
        xmax, ymax = xe[-1], ye[0]
        pts = [(xe[1], ye[1]), (xe[2], ye[3]), (xe[0], ye[2]), (xe[-1], ye[-1]),
               (xe[-1], ye[0]), (xe[0], ye[-1]), (0.5 * (xe[1] + xe[2]), ye[2]),
               (xe[3], 0.5 * (ye[1] + ye[2])), (xe[1] + 0.25, ye[1] - 0.25)]
    else:
        xmax, ymax = 90.0, 60.0
        pts = list(MESH_VERTS) + [(37.5, 52.5), (52.5, 37.5), (75, 15), (15, 45), (30, 15)]
    # Vertex and unstructured grids count a point within half of matplotlib's 1e-9 stroke
    # radius as inside: on the rotated grids 4e-10 past the east edge is in, 6e-10 is out
    # (unrotated, FloPy's bounding-box test rejects both first).
    pts += [(xmin - 1, 10), (10, ymax + 1), (xmax + 1e-9, 10), (xmax * 0.37, ymax * 0.61),
            (xmax + 4e-10, 10), (xmax + 6e-10, 10)]
    return [(float(x), float(y)) for x, y in pts]


def intersect_cases(g):
    cases = []
    for lx, ly in local_points(g):
        wx, wy = to_world(g, lx, ly)
        for x, y, local in ((wx, wy, False), (lx, ly, True)):
            r = g.intersect(x, y, local=local, forgive=True)
            cases.append({"x": x, "y": y, "local": local, "result": norm(r)})
        tb = np.ravel(g.top_botm)
        lo, hi = float(tb.min()), float(tb.max())
        zs = [lo + 0.25 * (hi - lo), lo + 0.75 * (hi - lo), 1000.0, -1000.0, float(tb[0]), float(tb[-1])]
        hit = norm(g.intersect(wx, wy, forgive=True))
        if hit is not None:
            # the bottom of the first layer at the cell found: a face shared by two layers
            zs.append(float(g.top_botm[1][tuple(hit)] if g.grid_type != "unstructured" else g.botm[hit[0]]))
        for z in zs:
            r = g.intersect(wx, wy, z=z, forgive=True)
            cases.append({"x": wx, "y": wy, "z": z, "local": False, "result": norm(r)})
    return cases


def norm(r):
    """FloPy answers as lists of ints with null for NaN/None; all-null becomes null."""
    vals = list(r) if isinstance(r, tuple) else [r]
    out = [None if v is None or (isinstance(v, float) and math.isnan(v)) else int(v) for v in vals]
    return None if all(v is None for v in out) else out


def shapes(g):
    """Points, lines and polygons in world coordinates, built from model coordinates so they
    hit cell corners and edges exactly as FloPy places them."""
    W = lambda pts: [to_world(g, x, y) for x, y in pts]
    if g.grid_type == "structured":
        xe, ye = (list(map(float, a)) for a in g.xyedges)
    else:
        xe, ye = [0.0, 30.0, 60.0, 90.0], [60.0, 30.0, 0.0]
    xm, ym = xe[-1], ye[0]
    far = (2 * xe[1] - xe[0], 2 * ye[1] - ye[2])
    pts = {
        "inside": W([(0.3 * xm, 0.4 * ym)]),
        "corner": W([(xe[1], ye[1])]),
        "edge": W([(0.5 * (xe[1] + xe[2]), ye[2])]),
        "outside": W([(-5.0, -5.0)]),
        "multi": W([(xe[1], ye[1]), (0.7 * xm, 0.2 * ym), (xm + 3, 1.0), (xe[2], 0.5 * (ye[1] + ye[2])), (0.1 * xm, 0.9 * ym)]),
    }
    lines = {
        "diagonal": [W([(0.05 * xm, 0.93 * ym), (0.97 * xm, 0.06 * ym)])],
        "along_edge": [W([(xe[1], ye[0] + 5.0), (xe[1], ye[-1] - 5.0)])],
        "through_vertex": [W([(xe[0], ye[2]), far])],
        "polyline": [W([(-3.0, 0.5 * ym), (xe[2], 0.5 * ym), (xe[2], ye[1]), (xm, ye[1]), (xm, ye[-1]), (xm + 4, -2.0)])],
        "boundary": [W([(xe[0], ye[-1]), (xm, ye[-1])])],
        "multi": [W([(0.1 * xm, 0.1 * ym), (0.4 * xm, 0.8 * ym)]), W([(0.6 * xm, 0.9 * ym), (0.9 * xm, 0.3 * ym), (0.5 * xm, 0.15 * ym)])],
        "outside": [W([(-10.0, -10.0), (-1.0, -20.0)])],
        "vertex_to_vertex": [W([(xe[1], ye[1]), (xe[1], ye[2]), (xe[2], ye[2])])],
    }
    polys = {
        "patch": [(W([(0.15 * xm, 0.2 * ym), (0.8 * xm, 0.3 * ym), (0.6 * xm, 0.85 * ym), (0.2 * xm, 0.7 * ym)]), [])],
        "holed": [(W([(0.05 * xm, 0.05 * ym), (0.95 * xm, 0.05 * ym), (0.95 * xm, 0.95 * ym), (0.05 * xm, 0.95 * ym)]),
                   [W([(0.3 * xm, 0.3 * ym), (0.3 * xm, 0.6 * ym), (0.55 * xm, 0.6 * ym), (0.55 * xm, 0.3 * ym)])])],
        "star": [(W([(0.5 * xm, 0.95 * ym), (0.6 * xm, 0.6 * ym), (0.95 * xm, 0.55 * ym), (0.62 * xm, 0.4 * ym),
                     (0.75 * xm, 0.05 * ym), (0.5 * xm, 0.3 * ym), (0.25 * xm, 0.05 * ym), (0.38 * xm, 0.4 * ym),
                     (0.05 * xm, 0.55 * ym), (0.4 * xm, 0.6 * ym)]), [])],
        "cell_union": [(W([(xe[0], ye[0]), (xe[2], ye[0]), (xe[2], ye[2]), (xe[0], ye[2])]), [])],
        "touching": [(W([(xe[1], ye[0]), (xe[1], ye[0] + 7.0), (xe[0], ye[0] + 7.0), (xe[0], ye[0])]), [])],
        "outside_part": [(W([(-20.0, -20.0), (0.4 * xm, -20.0), (0.4 * xm, 0.3 * ym), (-20.0, 0.3 * ym)]), [])],
        "multi": [(W([(0.1 * xm, 0.1 * ym), (0.3 * xm, 0.1 * ym), (0.2 * xm, 0.4 * ym)]), []),
                  (W([(0.6 * xm, 0.6 * ym), (0.9 * xm, 0.6 * ym), (0.9 * xm, 0.9 * ym), (0.6 * xm, 0.9 * ym)]), [])],
    }
    return pts, lines, polys


def ill_conditioned(gi, rings):
    """True when a grid corner lies within 1e-9 of a shape edge without lying exactly on
    it. There the crossing point is ill-conditioned and GEOS may fall back to snapping, so
    FloPy's split between neighbouring cells, and even its total, depends on rounding."""
    corners = {c for geom in gi.geoms for c in geom.exterior.coords}
    for ring in rings:
        for a, b in zip(ring[:-1], ring[1:]):
            ax, ay, bx, by = (Fraction(v) for v in (*a, *b))
            length = math.hypot(b[0] - a[0], b[1] - a[1])
            if length == 0.0:
                continue
            for cx, cy in corners:
                t = ((cx - a[0]) * (b[0] - a[0]) + (cy - a[1]) * (b[1] - a[1])) / length**2
                if not 0.0 <= t <= 1.0:
                    continue
                det = (ax - Fraction(cx)) * (by - Fraction(cy)) - (ay - Fraction(cy)) * (bx - Fraction(cx))
                if det != 0 and abs(float(det)) / length < 1e-9:
                    return True
    return False


def per_cell_areas(gi, shp, frac):
    """Each cell's own polygon area straight from shapely, and the cells whose shapely
    result is a GeometryCollection (polygon plus a line along a cell edge).

    FloPy 3.12.0 rebuilds all GeometryCollection results at once with np.apply_along_axis,
    which gives every such cell the polygons of all of them, so its area there is the sum
    over those cells. This independent answer lets the tests show that.
    """
    own, gc = [], []
    for c, geom in enumerate(gi.geoms):
        ix = shapely.intersection(shp, geom)
        if ix.geom_type == "GeometryCollection":
            gc.append(c)
        polys = [p for p in shapely.get_parts(ix) if p.geom_type in ("Polygon", "MultiPolygon")]
        a = float(sum(p.area for p in polys))
        if a > 0 and (not frac or a / geom.area >= frac):
            own.append({"cellid": c, "area": a})
    return own, gc


def gridintersect_cases(g):
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        gi = GridIntersect(g)
    pts, lines, polys = shapes(g)
    grid_area = shapely.union_all(gi.geoms)
    out = {"points": [], "lines": [], "polygons": [], "points_to_cellids": []}
    for name, p in pts.items():
        shp = Point(p[0]) if len(p) == 1 else shapely.MultiPoint(p)
        for ra in (False, True):
            rec = gi.intersect(shp, return_all_intersections=ra, geo_dataframe=False)
            res = [{"cellid": int(c), "points": [list(q.coords[0][:2]) for q in shapely.get_parts(s)]}
                   for c, s in zip(rec.cellid, rec.ixshapes)]
            out["points"].append({"name": name, "points": p, "return_all": ra, "result": res})
    for name, parts in lines.items():
        shp = LineString(parts[0]) if len(parts) == 1 else MultiLineString(parts)
        for ra in (False, True):
            rec = gi.intersect(shp, return_all_intersections=ra, geo_dataframe=False)
            res = [{"cellid": int(c), "length": float(l)} for c, l in zip(rec.cellid, rec.lengths)]
            out["lines"].append({"name": name, "parts": parts, "return_all": ra, "result": res,
                                 "ill_conditioned": ill_conditioned(gi, parts),
                                 "inside_total": shapely.intersection(shp, grid_area).length})
    for name, parts in polys.items():
        shp = Polygon(*parts[0]) if len(parts) == 1 else MultiPolygon([Polygon(s, h) for s, h in parts])
        for frac in (None, 0.5):
            rec = gi.intersect(shp, min_area_fraction=frac, geo_dataframe=False)
            res = [{"cellid": int(c), "area": float(a)} for c, a in zip(rec.cellid, rec.areas)]
            own, gc = per_cell_areas(gi, shp, frac)
            out["polygons"].append({"name": name, "parts": [{"shell": s, "holes": h} for s, h in parts],
                                    "min_area_fraction": frac, "result": res,
                                    "shapely_result": own, "gc_cells": gc,
                                    "inside_total": shapely.intersection(shp, grid_area).area,
                                    "ill_conditioned": ill_conditioned(
                                        gi, [r + r[:1] for s, h in parts for r in [s, *h]])})
    if g.grid_type != "unstructured":
        tb = np.ravel(g.top_botm)
        z_top, z_face = float(tb[0]), float(tb[g.ncpl])
        p3 = [(*pts["inside"][0], 25.0), (*pts["corner"][0], 45.0), (*pts["edge"][0], z_top),
              (*pts["inside"][0], z_face), (*pts["inside"][0], 1000.0), (*pts["outside"][0], 30.0),
              (*pts["inside"][0], float(tb[-g.ncpl:].min()) - 1.0)]
        rec = gi.points_to_cellids(np.array([Point(*q) for q in p3]), handle_z=True, dataframe=False)
        rec = np.ma.getdata(rec)
        cid, lay = rec["cellid"], rec["layer"]
        out["points_to_cellids"] = [{"point": list(q), "cellid": int(c) if c >= 0 else None,
                                     "layer": int(k) if c >= 0 and k >= 0 else None}
                                    for q, c, k in zip(p3, cid, lay)]
    return out


def main():
    grids = [
        structured("s_plain", [10.0, 20.0, 15.0, 5.0, 30.0], [12.0, 8.0, 20.0, 10.0], 3),
        structured("s_rot", [10.1, 20.3, 15.7, 5.2, 30.9], [12.3, 8.1, 20.7, 10.9], 2,
                   xoff=1000.5, yoff=2000.25, angrot=30.0),
        structured("s_wide", [1.1 + 0.3 * j for j in range(11)], [0.7 + 0.1 * i for i in range(13)], 2,
                   xoff=-350.75, yoff=125.125, angrot=-17.5),
        vertex("v_mesh", 2),
        vertex("v_rot", 2, xoff=500.0, yoff=-200.0, angrot=-40.0),
        unstructured("u_layered", MESH_CELLS, MESH_CENTRES, [8, 8]),
        unstructured("u_varies", MESH_CELLS + COARSE_CELLS, MESH_CENTRES + COARSE_CENTRES, [8, 2]),
        unstructured("u_rot", MESH_CELLS, MESH_CENTRES, [8], xoff=12.5, yoff=-7.25, angrot=63.0),
    ]
    OUT.mkdir(parents=True, exist_ok=True)
    for name, kind, g, inp in grids:
        data = {"name": name, "kind": kind, "flopy": flopy.__version__, "shapely": shapely.__version__,
                "input": inp, "props": props(g), "intersect": intersect_cases(g)}
        if kind != "unstructured" or len(g.ncpl) == 1:
            data["gridintersect"] = gridintersect_cases(g)
        # LF on every platform, as the repository stores it, so a rerun shows no change.
        with open(OUT / f"{name}.json", "w", encoding="utf-8", newline="\n") as f:
            f.write(json.dumps(clean(data), indent=1) + "\n")
        print(name, "written")


if __name__ == "__main__":
    main()
