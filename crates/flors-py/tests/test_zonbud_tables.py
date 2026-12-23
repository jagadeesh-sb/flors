"""flors' zone budget DataFrames, volumes and attribute rules against FloPy 3.12.0's
``ZoneBudget6``, on the DIS and DISU examples."""

import importlib
import os
import shutil

import flopy
import flors
import numpy as np
import pandas as pd
import pytest
from conftest import assert_same
from pandas.testing import assert_frame_equal
from test_zonbud import ZBUD6, build_pair, izone_for, text


@pytest.fixture(scope="module", params=["dis", "disu"])
def pair(request, runs, tmp_path_factory):
    root = tmp_path_factory.mktemp(f"zbt_{request.param}")
    return build_pair(runs[request.param], root, "mod3")


FRAMES = [
    {},
    {"net": True},
    {"pivot": True},
    {"index_key": "kstpkper"},
    {"start_datetime": "2000-01-01", "timeunit": "days"},
    {"start_datetime": "2000-01-01", "timeunit": "H", "pivot": True},
    {"names": ["ZONE_1"], "zones": [2, 3]},
]


@pytest.mark.parametrize("kw", FRAMES, ids=lambda kw: "-".join(kw) or "all")
def test_dataframes_match_flopy(pair, kw):
    theirs, ours, *_ = pair
    copy = {k: (list(v) if isinstance(v, list) else v) for k, v in kw.items()}
    a = ours.get_dataframes(**copy)
    b = theirs.get_dataframes(
        **{k: (list(v) if isinstance(v, list) else v) for k, v in kw.items()}
    )
    assert_frame_equal(a, b, check_exact=True)


@pytest.mark.parametrize("extrapolate", [False, True])
def test_volumetric_budget_matches_flopy(pair, extrapolate):
    theirs, ours, model, *_ = pair
    mt = model.modeltime
    a = ours.get_volumetric_budget(mt, extrapolate_kper=extrapolate)
    b = theirs.get_volumetric_budget(mt, extrapolate_kper=extrapolate)
    assert_frame_equal(a, b, check_exact=True)


def test_planted_dataframe_change_is_caught(pair):
    theirs, ours, *_ = pair
    a, b = ours.get_dataframes(), theirs.get_dataframes()
    a.iloc[2, 0] += 1e-9
    with pytest.raises(AssertionError):
        assert_frame_equal(a, b, check_exact=True)


def test_layered_zone_file_gives_flopys_budget(pair, tmp_path):
    """IZONE LAYERED (not written by FloPy) gives zbud6 the same zones on a DIS grid; a
    DISU grid has no layers, so it is refused before anything is written."""
    theirs, _, model, a, b = pair
    ws = tmp_path / "layered"
    shutil.copytree(b, ws)
    zb = flors.ZoneBudget6(model_ws=str(ws))
    zf = flors.ZoneFile6(zb, izone_for(model, "mod3"))
    zf.layered = True
    zb.add_package("cbc", os.path.basename(theirs.bud.filename))
    zb.add_package("grb", os.path.basename(theirs.grb.filename))
    if model.modelgrid.grid_type == "unstructured":
        with pytest.raises(ValueError):
            zb.write_input()
        return
    zb.write_input()
    assert "IZONE LAYERED" in text(ws / "zonebud.zon")
    assert zb.run_model(exe_name=ZBUD6, silent=True)[0]
    assert (ws / "zonebud.csv").read_bytes() == (a / "zonebud.csv").read_bytes()
    assert_same(zb.get_budget(), theirs.get_budget())


def test_attribute_rules_follow_flopy(tmp_path):
    for zb in (flors.ZoneBudget6(model_ws=str(tmp_path)), flopy.utils.zonbud.ZoneBudget6()):
        with pytest.raises(AttributeError):
            zb.model_ws = "elsewhere"
        with pytest.raises(KeyError):
            zb.add_package("wel", "x.wel")
        zb.change_model_name("other")
        assert zb.name == "other" and zb._extension == ".zbnam"
    zb = flors.ZoneBudget6("named", model_ws=str(tmp_path), extension="zb")
    zf = flors.ZoneFile6(
        zb, np.array([[1, 2], [0, 2]]), extension="zn", aliases={2: "a b", 9: "x"}
    )
    assert zf.filename == "named.zn" and zf.ncells == 4
    assert zf._zonenamedict == {1: "ZONE_1", 2: "a_b"} and zf.aliases == {2: "a_b"}
    zb.name = "renamed"
    assert zf.filename == "renamed.zn"
    with pytest.raises(NotImplementedError):
        flors.ZoneBudget6.load("x.zbnam")
    flors.ZoneFile6(zb, np.array([1.0, 2.0]))
    with pytest.raises(ValueError):
        zb.write_input()


def test_flopy_module_path_serves_flors():
    mod = importlib.import_module("flors.utils.zonbud")
    assert mod.ZoneBudget6 is flors.ZoneBudget6 and mod.ZoneFile6 is flors.ZoneFile6
    assert flors.utils.ZoneBudget6 is flors.ZoneBudget6


def test_get_budget_reads_another_csv(pair, tmp_path):
    """``get_budget(f=...)`` reads the file given; a changed number there is read. Both
    read their own CSV again at the end, as the module's other tests share them."""
    theirs, ours, _, a, b = pair
    src = (a / "zonebud.csv").read_text()
    lines = src.splitlines()
    fields = lines[1].split(",")
    fields[4] = "12345.5"
    lines[1] = ",".join(fields)
    (tmp_path / "other.csv").write_text("\n".join(lines) + "\n")
    try:
        got = ours.get_budget(f=str(tmp_path / "other.csv"))
        want = theirs.get_budget(f=str(tmp_path / "other.csv"))
        assert_same(got, want)
        assert got[0]["ZONE_1"] == 12345.5
        assert isinstance(pd.DataFrame.from_records(got), pd.DataFrame)
    finally:
        ours.get_budget(f=str(b / "zonebud.csv"))
        theirs.get_budget(f=str(a / "zonebud.csv"))
