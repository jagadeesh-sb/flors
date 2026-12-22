"""flors.MfGrdFile against flopy.mf6.utils.MfGrdFile on DIS, DISV and DISU grid files."""

import shutil

import flors
import numpy as np
import pytest
from conftest import assert_same, files
from flopy.mf6.utils import MfGrdFile

PROPERTIES = [
    "version", "grid_type", "nlay", "nrow", "ncol", "ncpl", "ncells", "nodes", "shape",
    "xorigin", "yorigin", "angrot", "idomain", "delr", "delc", "top", "bot", "nja", "ia",
    "ja", "iavert", "javert", "iverts", "verts", "cellcenters", "cell2d",
]  # fmt: skip


@pytest.mark.parametrize(("case", "name"), files("grbs"))
def test_every_property_matches_flopy(runs, case, name):
    path = runs[case] / name
    a, b = flors.MfGrdFile(path), MfGrdFile(path)
    checked = 0
    for prop in PROPERTIES:
        try:
            want = getattr(b, prop)
        except (AttributeError, TypeError, ValueError) as e:
            # A property FloPy cannot give for this grid type must fail in flors as well.
            with pytest.raises(type(e)):
                getattr(a, prop)
            continue
        assert_same(getattr(a, prop), want)
        checked += 1
    assert checked >= 15


@pytest.mark.parametrize(("case", "name"), files("grbs"))
def test_modelgrid_matches_flopy(runs, case, name):
    path = runs[case] / name
    a, b = flors.MfGrdFile(path).modelgrid, MfGrdFile(path).modelgrid
    assert a.grid_type == b.grid_type
    for prop in ("shape", "extent", "xcellcenters", "ycellcenters", "top", "botm", "area"):
        assert_same(getattr(a, prop), getattr(b, prop))


def test_planted_origin_change_is_caught(runs, scratch):
    """Change XORIGIN in a copy of the grid file: the comparison must fail."""
    src = runs["dis"] / "ex-gwf-advtidal.dis.grb"
    bad = scratch / "tampered.grb"
    shutil.copy(src, bad)
    raw = bytearray(bad.read_bytes())
    # Values follow the text header in the order of its definition lines; XORIGIN is the
    # first DOUBLE, after the five INTEGER scalars NCELLS, NLAY, NROW, NCOL and NJA.
    head = MfGrdFile(src)
    pos = _data_offset(raw) + 5 * 4
    assert np.frombuffer(raw, "<f8", 1, pos)[0] == head.xorigin
    raw[pos : pos + 8] = np.float64(head.xorigin + 1.0).tobytes()
    bad.write_bytes(bytes(raw))
    with pytest.raises(AssertionError):
        assert_same(flors.MfGrdFile(bad).xorigin, head.xorigin)
    assert_same(flors.MfGrdFile(bad).xorigin, MfGrdFile(bad).xorigin)


def _data_offset(raw):
    """Bytes before the data: the four 50-byte header lines plus one 100-byte line per
    definition (MODFLOW 6's grid-file layout)."""
    ntxt = int(raw[100:150].split()[1])
    lentxt = int(raw[150:200].split()[1])
    return 200 + ntxt * lentxt
