"""flors grids against flopy.discretization grids: properties, shapes and point lookup."""

import flopy.discretization as fd
import flors
import numpy as np
import pytest
from conftest import assert_same, files
from flopy.mf6.utils import MfGrdFile

COMMON = [
    "grid_type", "nlay", "ncpl", "nnodes", "nvert", "shape", "extent", "xcellcenters",
    "ycellcenters", "zcellcenters", "xvertices", "yvertices", "top", "botm", "top_botm",
    "idomain", "area", "cell_thickness", "iverts", "verts", "xoffset", "yoffset", "angrot",
    "angrot_radians",
]  # fmt: skip
EXTRA = {
    "structured": ["nrow", "ncol", "delr", "delc", "xyedges", "xycenters"],
    "vertex": ["cell2d"],
    "unstructured": ["grid_varies_by_layer"],
}


def _same_grid(a, b):
    for prop in COMMON + EXTRA[b.grid_type]:
        assert_same(getattr(a, prop), getattr(b, prop)), prop


def _rotated(grb, lib, xoff=1250.5, yoff=-310.25, angrot=27.5):
    """The grid of a grid file moved and rotated, built through the public constructors."""
    if grb.grid_type == "DIS":
        top = grb.top.reshape(grb.nrow, grb.ncol)
        botm = grb.bot.reshape(grb.nlay, grb.nrow, grb.ncol)
        return lib.StructuredGrid(
            grb.delc, grb.delr, top, botm, xoff=xoff, yoff=yoff, angrot=angrot
        )
    if grb.grid_type == "DISV":
        verts, cell2d = grb.cell2d
        botm = grb.bot.reshape(grb.nlay, grb.ncpl)
        return lib.VertexGrid(verts, cell2d, grb.top, botm, xoff=xoff, yoff=yoff, angrot=angrot)
    c = grb.cellcenters
    return lib.UnstructuredGrid(
        grb.verts,
        grb.iverts,
        c[:, 0],
        c[:, 1],
        grb.top,
        grb.bot,
        xoff=xoff,
        yoff=yoff,
        angrot=angrot,
    )


@pytest.mark.parametrize(("case", "name"), files("grbs"))
def test_grid_file_grids_match_flopy(runs, case, name):
    path = runs[case] / name
    _same_grid(flors.MfGrdFile(path).modelgrid, MfGrdFile(path).modelgrid)


@pytest.mark.parametrize(("case", "name"), files("grbs"))
def test_moved_and_rotated_grids_match_flopy(runs, case, name):
    grb = MfGrdFile(runs[case] / name)
    a, b = _rotated(grb, flors.discretization), _rotated(grb, fd)
    _same_grid(a, b)
    x, y = b.xcellcenters, b.ycellcenters
    assert_same(a.get_local_coords(x, y), b.get_local_coords(x, y))
    assert_same(a.get_coords(1.5, 2.5), b.get_coords(1.5, 2.5))


@pytest.mark.parametrize(("case", "name"), files("grbs"))
def test_point_lookup_matches_flopy(runs, case, name):
    grb = MfGrdFile(runs[case] / name)
    a, b = _rotated(grb, flors.discretization), _rotated(grb, fd)
    xmin, xmax, ymin, ymax = b.extent
    rng = np.random.default_rng(7)
    # Random points over the extent plus cell centres, which thin rotated grids need to
    # have enough points inside.
    pick = rng.choice(np.ravel(b.xcellcenters).size, 40)
    xs = np.concatenate((rng.uniform(xmin - 5, xmax + 5, 150), np.ravel(b.xcellcenters)[pick]))
    ys = np.concatenate((rng.uniform(ymin - 5, ymax + 5, 150), np.ravel(b.ycellcenters)[pick]))
    for x, y in zip(xs, ys):
        assert_same(a.intersect(x, y, forgive=True), b.intersect(x, y, forgive=True))
    inside = [b.intersect(x, y, forgive=True) for x, y in zip(xs, ys)]
    keep = [i for i, h in enumerate(inside) if not np.any(np.isnan(np.asarray(h, dtype=float)))]
    assert len(keep) > 20
    assert_same(a.intersect(xs[keep], ys[keep]), b.intersect(xs[keep], ys[keep]))
    if b.grid_type != "unstructured":
        z = np.full(len(keep), float(np.mean(b.top_botm[:2])))
        assert_same(a.intersect(xs[keep], ys[keep], z), b.intersect(xs[keep], ys[keep], z))


def test_outside_point_raises_like_flopy(runs):
    grb = MfGrdFile(runs["dis"] / "ex-gwf-advtidal.dis.grb")
    for g in (_rotated(grb, flors.discretization), _rotated(grb, fd)):
        with pytest.raises(ValueError):
            g.intersect(-1e9, -1e9)


def test_planted_rotation_change_is_caught(runs):
    """A grid rotated by a hair more than FloPy's must not compare equal."""
    grb = MfGrdFile(runs["disv"] / "ex-gwf-u1disv.disv.grb")
    with pytest.raises(AssertionError):
        _same_grid(_rotated(grb, flors.discretization, angrot=27.5 + 1e-9), _rotated(grb, fd))
