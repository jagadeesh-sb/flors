"""The same zone budget built by FloPy 3.12.0 (``model.output.zonebudget``) and by flors
(``flors.ZoneBudget6`` with ``ZoneFile6``) on copies of one example run, each written and
run with zbud6 in its own folder."""

import shutil
from pathlib import Path

import flopy
import flors
import numpy as np
import pytest
from conftest import MF6, assert_same

ZBUD6 = str(Path(MF6).with_name("zbud6" + Path(MF6).suffix))
PATTERNS = {"mod3": lambda i: i % 3 + 1, "with0": lambda i: (7 * i) % 4}
ALIASES = {1: "north west", 3: "river"}


def izone_for(model, pattern):
    n = model.modelgrid.nnodes
    return np.array([PATTERNS[pattern](i) for i in range(n)]).reshape(model.modelgrid.shape)


def build_pair(run_ws, root, pattern, aliases=False):
    """(FloPy's ZoneBudget6, flors' ZoneBudget6, FloPy model, their folders), both run."""
    ws_a, ws_b = root / "flopy", root / "flors"
    shutil.copytree(run_ws, ws_a)
    shutil.copytree(run_ws, ws_b)
    sim = flopy.mf6.MFSimulation.load(sim_ws=str(ws_a), verbosity_level=0)
    model = sim.get_model()
    izone = izone_for(model, pattern)
    names = {} if not aliases else dict(ALIASES)
    theirs = model.output.zonebudget(izone)
    if aliases:
        flopy.utils.zonbud.ZoneFile6(theirs, izone, aliases=dict(names))
    ours = flors.ZoneBudget6(model_ws=str(ws_b))
    flors.ZoneFile6(ours, izone, aliases=dict(names) if aliases else None)
    ours.bud = flors.CellBudgetFile(str(ws_b / Path(theirs.bud.filename).name))
    ours.grb = str(ws_b / Path(theirs.grb.filename).name)
    for zb in (theirs, ours):
        zb.write_input()
        ok, buff = zb.run_model(exe_name=ZBUD6, silent=True)
        assert ok and buff == []
    return theirs, ours, model, ws_a, ws_b


def text(path):
    """A text file with its line endings made LF: FloPy writes CRLF on Windows."""
    return Path(path).read_bytes().replace(b"\r\n", b"\n").decode()


CASES = ["dis", "disv", "disu"]


@pytest.fixture(scope="module", params=[(c, p) for c in CASES for p in PATTERNS], ids=str)
def pair(request, runs, tmp_path_factory):
    case, pattern = request.param
    root = tmp_path_factory.mktemp(f"zb_{case}_{pattern}")
    return build_pair(runs[case], root, pattern, aliases=pattern == "with0")


def test_zone_and_name_files_match_flopy(pair):
    theirs, ours, _, a, b = pair
    for f in ("zonebud.zon", "zonebud.zbnam"):
        assert text(b / f) == text(a / f), f
    assert ours.package_dict.keys() == theirs.package_dict.keys()


def test_zbud6_output_matches_flopy_byte_for_byte(pair):
    _, _, _, a, b = pair
    for f in ("zonebud.csv", "zonebud.lst"):
        assert (b / f).read_bytes() == (a / f).read_bytes(), f


SELECTIONS = [
    {},
    {"net": True},
    {"pivot": True},
    {"names": "ZONE_1"},
    {"names": ["ZONE_2", "TOTAL_IN"], "zones": 1},
    {"zones": [2, 1]},
    {"names": ["ZONE_1", "FROM_ZONE_0"], "zones": [1, 3], "net": True},
    {"net": True, "pivot": True},
]


@pytest.mark.parametrize("kw", SELECTIONS, ids=lambda kw: "-".join(kw) or "all")
def test_get_budget_matches_flopy(pair, kw):
    theirs, ours, *_ = pair
    a = ours.get_budget(**{k: (list(v) if isinstance(v, list) else v) for k, v in kw.items()})
    b = theirs.get_budget(**{k: (list(v) if isinstance(v, list) else v) for k, v in kw.items()})
    assert type(a) is type(b)
    assert_same(a, b)


def test_planted_changes_are_caught(pair, tmp_path):
    """One changed zone gives another zone file and other zbud6 output; one changed value
    or name in the record array fails the comparison."""
    theirs, ours, _, a, b = pair
    izone = np.array(ours.zon.izone, copy=True)
    izone.flat[0] = izone.flat[0] % 3 + 1
    shutil.copytree(b, tmp_path / "planted")
    zb = flors.ZoneBudget6(model_ws=str(tmp_path / "planted"))
    flors.ZoneFile6(zb, izone)
    zb.add_package("BUD", Path(theirs.bud.filename).name)
    zb.add_package("grb", Path(theirs.grb.filename).name)
    zb.write_input()
    assert zb.run_model(exe_name=ZBUD6, silent=True)[0]
    assert text(tmp_path / "planted" / "zonebud.zon") != text(a / "zonebud.zon")
    assert text(tmp_path / "planted" / "zonebud.zbnam") == text(a / "zonebud.zbnam")
    csv = (tmp_path / "planted" / "zonebud.csv").read_bytes()
    assert csv != (a / "zonebud.csv").read_bytes()
    want = theirs.get_budget()
    got = ours.get_budget()
    got[want.dtype.names[-1]][3] += 1e-9
    with pytest.raises(AssertionError):
        assert_same(got, want)
    got = ours.get_budget()
    got["name"][0] = "OTHER"
    with pytest.raises(AssertionError):
        assert_same(got, want)


def test_run_model_finds_the_program_as_flopy_does(runs, tmp_path, monkeypatch):
    """FloPy's ``resolve_exe`` finds a bare program name or a relative path in the caller's
    folder, though zbud6 runs in ``model_ws``; a missing program fails in both."""
    theirs, ours, *_ = build_pair(runs["disv"], tmp_path / "pair", "mod3")
    local = tmp_path / "caller"
    local.mkdir()
    shutil.copy(ZBUD6, local / Path(ZBUD6).name)
    monkeypatch.chdir(local)
    for exe in ("zbud6", str(Path(".") / Path(ZBUD6).name)):
        got = ours.run_model(exe_name=exe, silent=True)
        assert got == theirs.run_model(exe_name=exe, silent=True) == (True, []), exe
    for zb in (theirs, ours):
        with pytest.raises(FileNotFoundError):
            zb.run_model(exe_name="no_such_zbud6", silent=True)


def test_run_model_prints_zbud6_output_as_flopy_does(runs, tmp_path, capsys):
    """Not silent, both print zbud6's lines through Python's print, so a notebook or
    ``capsys`` sees them; FloPy prints the program's path first."""
    theirs, ours, *_ = build_pair(runs["disv"], tmp_path, "mod3")
    capsys.readouterr()
    theirs.run_model(exe_name=ZBUD6)
    want = capsys.readouterr().out.splitlines()
    ours.run_model(exe_name=ZBUD6)
    got = capsys.readouterr().out.splitlines()
    assert want[0].startswith("FloPy is using") and len(want) > 2
    assert got == want[1:]
    assert got[:-1] != want[1:]
