"""flors.Mf6ListBudget against flopy.utils.Mf6ListBudget on GWF, GWT and GWE list files."""

import shutil

import flopy
import flors
import numpy as np
import pytest
from conftest import assert_same, files


def _pair(runs, case, name, key):
    path = runs[case] / name
    return flors.Mf6ListBudget(path, budgetkey=key), flopy.utils.Mf6ListBudget(path, budgetkey=key)


def _without_tslen(rec):
    """FloPy leaves the cumulative tslen column uninitialised (whatever np.empty held),
    so that one column cannot be compared."""
    names = [n for n in rec.dtype.names if n != "tslen"]
    return rec[names]


@pytest.mark.parametrize(("case", "name", "key"), files("lists"))
def test_budgets_match_flopy(runs, case, name, key):
    a, b = _pair(runs, case, name, key)
    assert a.isvalid() and b.isvalid()
    assert_same(a.get_record_names(), b.get_record_names())
    assert_same(a.get_times(), b.get_times())
    assert_same(a.get_tslens(), b.get_tslens())
    assert_same(a.get_kstpkper(), b.get_kstpkper())
    assert_same(a.get_incremental(), b.get_incremental())
    assert_same(_without_tslen(a.get_cumulative()), _without_tslen(b.get_cumulative()))
    inc_a, cum_a = a.get_budget()
    inc_b, cum_b = b.get_budget()
    assert_same(inc_a, inc_b)
    assert_same(_without_tslen(cum_a), _without_tslen(cum_b))


@pytest.mark.parametrize(("case", "name", "key"), files("lists"))
def test_get_data_matches_flopy(runs, case, name, key):
    a, b = _pair(runs, case, name, key)
    for i, (kk, t) in enumerate(zip(b.get_kstpkper(), b.get_times())):
        assert_same(a.get_data(idx=i, incremental=True), b.get_data(idx=i, incremental=True))
        assert_same(
            a.get_data(kstpkper=kk, incremental=True), b.get_data(kstpkper=kk, incremental=True)
        )
        assert_same(a.get_data(totim=t, incremental=True), b.get_data(totim=t, incremental=True))
        got, want = a.get_data(idx=i), b.get_data(idx=i)
        keep = want["name"] != b"tslen"
        assert_same(got[keep], want[keep])


def test_planted_budget_change_is_caught(runs, scratch):
    """Change one printed rate in a copy of the list file: the comparison must fail."""
    src = runs["dis"] / "ex-gwf-advtidal.lst"
    bad = scratch / "tampered.lst"
    shutil.copy(src, bad)
    want = flopy.utils.Mf6ListBudget(src).get_incremental()
    text = bad.read_text()
    line = next(x for x in text.splitlines() if x.strip().startswith("STO-SS") and "=" in x)
    old = line.split("=")[-1].split()[0]
    new = "9" + old[1:] if old[0] != "9" else "8" + old[1:]
    bad.write_text(text.replace(line, line[::-1].replace(old[::-1], new[::-1], 1)[::-1], 1))
    with pytest.raises(AssertionError):
        assert_same(flors.Mf6ListBudget(bad).get_incremental(), want)
    assert_same(
        flors.Mf6ListBudget(bad).get_incremental(),
        flopy.utils.Mf6ListBudget(bad).get_incremental(),
    )
    assert np.isfinite(want["STO-SS_IN"]).all()
