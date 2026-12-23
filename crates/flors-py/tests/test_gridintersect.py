"""flors.GridIntersect against flopy.utils.GridIntersect for points, lines and polygons."""

import flopy
import flors
import numpy as np
import pytest
import shapely
from conftest import assert_same, files
from flopy.mf6.utils import MfGrdFile
from flopy.utils.gridintersect import GridIntersect

# Lengths and areas are computed geometry, not stored values: flors clips with its own
# code and GEOS with another, so they agree to rounding, not to the last bit.
RTOL = 1e-11


def _shapes(g):
    xmin, xmax, ymin, ymax = g.extent
    w, h = xmax - xmin, ymax - ymin
    cx, cy = xmin + 0.5 * w, ymin + 0.5 * h
    hole = [(cx - 0.03 * w, cy - 0.03 * h), (cx + 0.03 * w, cy - 0.03 * h), (cx, cy + 0.03 * h)]
    return {
        "point": shapely.Point(cx + 0.1 * w, cy + 0.13 * h),
        "multipoint": shapely.MultiPoint(
            [(cx + 0.1 * w, cy + 0.13 * h), (cx - 0.2 * w, cy - 0.31 * h), (xmax + 5, cy)]
        ),
        "line": shapely.LineString(
            [
                (xmin + 0.05 * w, ymin + 0.07 * h),
                (xmax - 0.11 * w, ymax - 0.2 * h),
                (cx, ymin + 0.3 * h),
            ]
        ),
        "polygon": shapely.Polygon(
            [
                (xmin + 0.1 * w, ymin + 0.12 * h),
                (xmax - 0.17 * w, ymin + 0.2 * h),
                (cx, ymax - 0.08 * h),
            ],
            [hole],
        ),
    }


def _grids(runs, case, name):
    path = runs[case] / name
    return flors.MfGrdFile(path).modelgrid, MfGrdFile(path).modelgrid


def _check(got, want, kind):
    assert got.dtype == want.dtype
    assert len(got) == len(want) > 0
    assert_same(got.cellid, want.cellid)
    assert_same(list(got.cellids), list(want.cellids))
    for col in ("row", "col"):
        if col in want.dtype.names:
            assert_same(got[col], want[col])
    for col in ("lengths", "areas"):
        if col in want.dtype.names:
            np.testing.assert_allclose(got[col], want[col], rtol=RTOL)
    if kind != "polygon":
        # FloPy's own cut points move in the last digit between GEOS versions (shapely
        # 2.0.2 and 2.2.0 give 221.36111110821426 and 221.3611111082143), so compare
        # the shapes to 1e-9 rather than bit for bit (normalised, since equals ignores
        # the order of parts and points).
        assert all(
            x.equals(y) or x.normalize().equals_exact(y.normalize(), 1e-9)
            for x, y in zip(got.ixshapes, want.ixshapes)
        )


@pytest.mark.parametrize(("case", "name"), files("grbs")[:3])
@pytest.mark.parametrize("kind", ["point", "multipoint", "line", "polygon"])
def test_shapes_match_flopy(runs, case, name, kind):
    a, b = _grids(runs, case, name)
    shp = _shapes(b)[kind]
    _check(
        flors.GridIntersect(a).intersect(shp),
        GridIntersect(b).intersect(shp, geo_dataframe=False),
        kind,
    )


@pytest.mark.parametrize(("case", "name"), files("grbs")[:2])
def test_points_to_cellids_matches_flopy(runs, case, name):
    a, b = _grids(runs, case, name)
    s = _shapes(b)
    pts = np.array([s["point"], shapely.Point(b.extent[1] + 5, b.extent[2] - 5)])
    got = flors.GridIntersect(a).points_to_cellids(pts, dataframe=False)
    want = GridIntersect(b).points_to_cellids(pts, dataframe=False)
    assert got.dtype == want.dtype
    assert_same(np.ma.getmaskarray(got), np.ma.getmaskarray(want))
    assert str(got) == str(want)


def test_min_area_fraction_matches_flopy(runs):
    a, b = _grids(runs, "dis", "ex-gwf-advtidal.dis.grb")
    shp = _shapes(b)["polygon"]
    got = flors.GridIntersect(a).intersect(shp, min_area_fraction=0.5)
    want = GridIntersect(b).intersect(shp, min_area_fraction=0.5, geo_dataframe=False)
    _check(got, want, "polygon")


def test_unbuilt_options_say_so(runs):
    a, _ = _grids(runs, "dis", "ex-gwf-advtidal.dis.grb")
    with pytest.raises(NotImplementedError):
        flors.GridIntersect(a).intersect(shapely.Point(1, 1), contains_centroid=True)
    with pytest.raises(NotImplementedError):
        flors.GridIntersect(a, local=True)


def test_planted_shifted_line_is_caught(runs):
    """A line moved by one metre must give lengths FloPy does not."""
    a, b = _grids(runs, "dis", "ex-gwf-advtidal.dis.grb")
    line = _shapes(b)["line"]
    moved = shapely.affinity.translate(line, xoff=1.0)
    with pytest.raises(AssertionError):
        _check(
            flors.GridIntersect(a).intersect(moved),
            GridIntersect(b).intersect(line, geo_dataframe=False),
            "line",
        )


# Two unit squares side by side: a mesh with no elevations, as scripts build for intersection.
VERTS = [[0, 0.0, 0.0], [1, 1.0, 0.0], [2, 2.0, 0.0], [3, 0.0, 1.0], [4, 1.0, 1.0], [5, 2.0, 1.0]]
CELL2D = [[0, 0.5, 0.5, 4, 0, 1, 4, 3], [1, 1.5, 0.5, 4, 1, 2, 5, 4]]


@pytest.mark.parametrize("kw", [{}, {"top": np.ones(2)}], ids=["bare", "top-only"])
def test_flat_meshes_intersect_without_elevations(kw):
    line = shapely.LineString([(0.05, 0.5), (1.95, 0.5)])
    out = []
    for lib in (flors, flopy):
        vertex = lib.discretization.VertexGrid(VERTS, CELL2D, ncpl=2, nlay=1, **kw)
        iverts = [c[4:] for c in CELL2D]
        unstructured = lib.discretization.UnstructuredGrid(
            VERTS, iverts, [0.5, 1.5], [0.5, 0.5], ncpl=[2], **kw
        )
        for g in (vertex, unstructured):
            r = lib.utils.GridIntersect(g).intersect(line)
            out.append((list(r.cellids), np.round(r.lengths, 12).tolist(), g.nlay, g.nnodes))
    assert out[:2] == out[2:]
    assert out[0][:2] == ([0, 1], [0.95, 0.95])
