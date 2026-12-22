"""flors.HeadFile against flopy.utils.HeadFile on heads, concentrations and temperatures."""

import shutil

import flopy
import flors
import numpy as np
import pytest
from conftest import CASES, assert_same, files


def _pair(runs, case, name, text):
    path = runs[case] / name
    return flors.HeadFile(path, text=text), flopy.utils.HeadFile(path, text=text)


@pytest.mark.parametrize(("case", "name", "text"), files("heads"))
def test_index_matches_flopy(runs, case, name, text):
    a, b = _pair(runs, case, name, text)
    assert_same(a.recordarray, b.recordarray)
    assert (a.nlay, a.nrow, a.ncol) == (b.nlay, b.nrow, b.ncol)
    assert_same(a.get_times(), b.get_times())
    assert_same(a.get_kstpkper(), b.get_kstpkper())


@pytest.mark.parametrize(("case", "name", "text"), files("heads"))
def test_every_array_matches_flopy(runs, case, name, text):
    a, b = _pair(runs, case, name, text)
    assert_same(a.get_alldata(), b.get_alldata())
    assert_same(a.get_alldata(mflay=0), b.get_alldata(mflay=0))
    for i, (kk, t) in enumerate(zip(b.get_kstpkper(), b.get_times())):
        assert_same(a.get_data(idx=i), b.get_data(idx=i))
        assert_same(a.get_data(kstpkper=kk), b.get_data(kstpkper=kk))
        assert_same(a.get_data(totim=t), b.get_data(totim=t))
    assert_same(a.get_data(), b.get_data())
    assert_same(a.get_data(mflay=a.nlay - 1), b.get_data(mflay=b.nlay - 1))


@pytest.mark.parametrize(("case", "name", "text"), files("heads"))
def test_time_series_match_flopy(runs, case, name, text):
    a, b = _pair(runs, case, name, text)
    shape = (b.nlay, b.nrow, b.ncol)
    cells = [tuple(min(c, s - 1) for c, s in zip(cell, shape)) for cell in CASES[case]["cells"]]
    assert_same(a.get_ts(cells), b.get_ts(cells))
    assert_same(a.get_ts(cells[0]), b.get_ts(cells[0]))


def test_missing_text_raises_like_flopy(runs):
    path = runs["dis"] / "ex-gwf-advtidal.hds"
    with pytest.raises(EOFError):
        flopy.utils.HeadFile(path, text="concentration")
    with pytest.raises(EOFError, match="no record with text"):
        flors.HeadFile(path, text="concentration")


def test_ucnfile_reads_concentrations(runs):
    path = runs["gwt"] / "gwt-p01-mf6.ucn"
    assert_same(
        flors.UcnFile(path).get_alldata(),
        flopy.utils.HeadFile(path, text="concentration").get_alldata(),
    )


def test_planted_value_change_is_caught(runs, scratch):
    """Change one stored head in a copy: the check above must see it."""
    src = runs["dis"] / "ex-gwf-advtidal.hds"
    bad = scratch / "tampered.hds"
    shutil.copy(src, bad)
    raw = bytearray(bad.read_bytes())
    # The first value of the first record sits after its 52-byte header.
    value = np.frombuffer(raw, dtype="<f8", count=1, offset=52)[0]
    raw[52:60] = np.float64(value + 1e-9).tobytes()
    bad.write_bytes(bytes(raw))
    with pytest.raises(AssertionError):
        assert_same(flors.HeadFile(bad).get_alldata(), flopy.utils.HeadFile(src).get_alldata())
    assert_same(flors.HeadFile(bad).get_alldata(), flopy.utils.HeadFile(bad).get_alldata())


@pytest.mark.parametrize(("case", "name", "text"), files("heads"))
def test_negative_and_bad_indices_behave_like_flopy(runs, case, name, text):
    """idx=-1 reads the last record; bad record and cell numbers raise FloPy's types."""
    a, b = _pair(runs, case, name, text)
    assert_same(a.get_data(idx=-1), b.get_data(idx=-1))
    for f in (a, b):
        with pytest.raises(IndexError):
            f.get_data(idx=len(a))
        with pytest.raises(ValueError, match="out of range"):
            f.get_ts((0, 0, -1))
        with pytest.raises(ValueError, match="out of range"):
            f.get_ts((a.nlay, 0, 0))


@pytest.mark.parametrize("name", ["ex-gwf-advtidal.dis", "ex-gwf-advtidal.dis.grb"])
def test_a_file_that_is_not_a_head_file_raises_eoferror_like_flopy(runs, name):
    for lib in (flors, flopy):
        with pytest.raises(EOFError):
            lib.utils.HeadFile(runs["dis"] / name)
