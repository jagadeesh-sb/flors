"""flors.Mf6Obs and flors.CsvFile against FloPy on CSV and binary observation output."""

import shutil

import flors
import pytest
from conftest import assert_same, files
from flopy.utils import Mf6Obs
from flopy.utils.observationfile import CsvFile


def _same_obs(a, b):
    assert_same(a.data, b.data)
    assert_same(a.get_times(), b.get_times())
    assert_same(a.get_ntimes(), b.get_ntimes())
    assert_same(a.get_nobs(), b.get_nobs())
    assert_same(a.get_obsnames(), b.get_obsnames())
    assert_same(a.get_data(), b.get_data())
    assert_same(a.get_data(idx=1), b.get_data(idx=1))
    name = b.get_obsnames()[-1]
    assert_same(a.get_data(obsname=name), b.get_data(obsname=name))
    t = b.get_times()[-1]
    assert_same(a.get_data(totim=t), b.get_data(totim=t))


@pytest.mark.parametrize(("case", "name"), files("obs_csv"))
def test_csv_observations_match_flopy(runs, case, name):
    path = runs[case] / name
    _same_obs(flors.Mf6Obs(path), Mf6Obs(path))


@pytest.mark.parametrize(("case", "name"), files("obs_bin"))
def test_binary_observations_match_flopy(runs, case, name):
    path = runs[case] / name
    _same_obs(flors.Mf6Obs(path, isBinary=True), Mf6Obs(path, isBinary=True))


@pytest.mark.parametrize(("case", "name"), files("budget_csv"))
def test_budget_csv_matches_flopy(runs, case, name):
    path = runs[case] / name
    a, b = flors.CsvFile(path), CsvFile(path)
    assert_same(a.data, b.data)
    assert_same(a.obsnames, b.obsnames)
    assert_same(a.nobs, b.nobs)


def test_planted_observation_change_is_caught(runs, scratch):
    """Change one observed value in a copy of a CSV file: the comparison must fail."""
    src = runs["dis"] / "ex-gwf-advtidal.obs.head.csv"
    bad = scratch / "tampered.csv"
    shutil.copy(src, bad)
    lines = bad.read_text().splitlines()
    cols = lines[1].split(",")
    cols[1] = repr(float(cols[1]) + 0.5)
    lines[1] = ",".join(cols)
    bad.write_text("\n".join(lines) + "\n")
    with pytest.raises(AssertionError):
        assert_same(flors.Mf6Obs(bad).data, Mf6Obs(src).data)
    assert_same(flors.Mf6Obs(bad).data, Mf6Obs(bad).data)
