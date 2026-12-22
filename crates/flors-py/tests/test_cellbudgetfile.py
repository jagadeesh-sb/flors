"""flors.CellBudgetFile against flopy.utils.CellBudgetFile on every record of five examples."""

import shutil

import flopy
import flors
import numpy as np
import pytest
from conftest import CASES, assert_same, files


def _pair(runs, case, name):
    path = runs[case] / name
    return flors.CellBudgetFile(path), flopy.utils.CellBudgetFile(path)


@pytest.mark.parametrize(("case", "name"), files("budgets"))
def test_index_matches_flopy(runs, case, name):
    a, b = _pair(runs, case, name)
    assert_same(a.recordarray, b.recordarray)
    assert (a.nlay, a.nrow, a.ncol) == (b.nlay, b.nrow, b.ncol)
    assert_same(a.get_times(), b.get_times())
    assert_same(a.get_kstpkper(), b.get_kstpkper())
    assert_same(a.get_unique_record_names(), b.get_unique_record_names())
    assert_same(a.get_unique_record_names(decode=True), b.get_unique_record_names(decode=True))
    assert_same(a.get_unique_package_names(), b.get_unique_package_names())
    assert_same(a.get_unique_package_names(to=True), b.get_unique_package_names(to=True))
    for text in b.get_unique_record_names():
        assert_same(a.get_indices(text), b.get_indices(text))


@pytest.mark.parametrize(("case", "name"), files("budgets"))
def test_every_record_matches_flopy(runs, case, name):
    a, b = _pair(runs, case, name)
    for i in range(len(b.recordarray)):
        assert_same(a.get_record(i), b.get_record(i))
        assert_same(a.get_data(idx=i), b.get_data(idx=i))
        assert_same(a.get_record(i, full3D=True), b.get_record(i, full3D=True))


@pytest.mark.parametrize(("case", "name"), files("budgets"))
def test_queries_by_text_time_and_step_match_flopy(runs, case, name):
    a, b = _pair(runs, case, name)
    kk, t = b.get_kstpkper()[-1], b.get_times()[-1]
    for text in b.get_unique_record_names(decode=True):
        assert_same(a.get_data(text=text), b.get_data(text=text))
        assert_same(a.get_data(text=text, kstpkper=kk), b.get_data(text=text, kstpkper=kk))
        assert_same(a.get_data(text=text, totim=t), b.get_data(text=text, totim=t))
        assert_same(a.get_data(text=text, full3D=True), b.get_data(text=text, full3D=True))


@pytest.mark.parametrize(("case", "name"), files("budgets"))
def test_time_series_match_flopy(runs, case, name):
    a, b = _pair(runs, case, name)
    shape = (b.nlay, b.nrow, b.ncol)
    cells = [tuple(min(c, s - 1) for c, s in zip(cell, shape)) for cell in CASES[case]["cells"]]
    for text in b.get_unique_record_names(decode=True):
        try:
            want = b.get_ts(cells, text=text)
        except IndexError:
            # Records not shaped like the grid (FLOW-JA-FACE) fail in FloPy; flors must too.
            with pytest.raises(IndexError):
                a.get_ts(cells, text=text)
            continue
        assert_same(a.get_ts(cells, text=text), want)


def test_missing_arguments_raise_like_flopy(runs):
    a, b = _pair(runs, "dis", "ex-gwf-advtidal.cbc")
    for f in (a, b):
        with pytest.raises(TypeError):
            f.get_data()
        with pytest.raises(ValueError):
            f.get_data(text="FLOW-JA-FACE", variable="node")


def test_planted_flow_change_is_caught(runs, scratch):
    """Change one flow in a copy of the budget file: the comparison must fail."""
    src = runs["dis"] / "ex-gwf-advtidal.cbc"
    bad = scratch / "tampered.cbc"
    shutil.copy(src, bad)
    raw = bytearray(bad.read_bytes())
    # The first record is FLOW-JA-FACE written with IMETH 1: its values follow the
    # 64-byte header.
    value = np.frombuffer(raw, dtype="<f8", count=1, offset=64)[0]
    raw[64:72] = np.float64(value + 1.0).tobytes()
    bad.write_bytes(bytes(raw))
    with pytest.raises(AssertionError):
        assert_same(
            flors.CellBudgetFile(bad).get_record(0), flopy.utils.CellBudgetFile(src).get_record(0)
        )
    assert_same(
        flors.CellBudgetFile(bad).get_record(0), flopy.utils.CellBudgetFile(bad).get_record(0)
    )


@pytest.mark.parametrize(("case", "name"), files("budgets"))
def test_record_numbers_count_from_the_end_and_check_range(runs, case, name):
    """idx=-1 is the last record, as in FloPy; a record past the end raises IndexError."""
    a, b = _pair(runs, case, name)
    assert_same(a.get_record(-1), b.get_record(-1))
    assert_same(a.get_data(idx=-1), b.get_data(idx=-1))
    assert_same(a.get_data(idx=[-1, 0]), b.get_data(idx=[-1, 0]))
    for f in (a, b):
        with pytest.raises(IndexError):
            f.get_data(idx=len(a))
        with pytest.raises(IndexError):
            f.get_record(-len(a) - 1)


def test_record_count_matches_flopy(runs):
    a, b = _pair(runs, "dis", "ex-gwf-advtidal.cbc")
    h = (flors.HeadFile(runs["dis"] / "ex-gwf-advtidal.hds"),)
    h += (flopy.utils.HeadFile(runs["dis"] / "ex-gwf-advtidal.hds"),)
    with pytest.warns(DeprecationWarning):
        assert a.get_nrecords() == b.get_nrecords() == len(b)
    with pytest.warns(DeprecationWarning):
        assert h[0].get_nrecords() == h[1].get_nrecords() == len(h[1])
