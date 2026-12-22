"""flors.MFSimulation against flopy.mf6.MFSimulation: load, read data, edit, write and run."""

import flopy
import flors
import numpy as np
import pytest
from conftest import CASES, MF6, assert_same


def _load(runs, case):
    ws = runs[case]
    return flors.MFSimulation.load(sim_ws=ws, exe_name=MF6), flopy.mf6.MFSimulation.load(
        sim_ws=ws, exe_name=MF6, verbosity_level=0
    )


def _models(a, b):
    assert a.model_names == b.model_names
    return [(a.get_model(n), b.get_model(n)) for n in b.model_names]


@pytest.mark.parametrize("case", list(CASES))
def test_models_and_packages_match_the_name_files(runs, case):
    a, b = _load(runs, case)
    for ma, mb in _models(a, b):
        assert ma.model_type == mb.model_type
        rows = mb.name_file.packages.get_data()
        want = [(r[0].lower().rstrip("6"), r[1]) for r in rows]
        assert [(p.package_type, p.filename) for p in ma.packagelist] == want


@pytest.mark.parametrize("case", list(CASES))
def test_arrays_match_flopy(runs, case):
    a, b = _load(runs, case)
    compared = 0
    for ma, mb in _models(a, b):
        for pa in ma.packagelist:
            pb = mb.get_package(pa.filename)
            for name, info in pa._variables().items():
                if not info[3] or info[2] == "period":
                    continue
                want = getattr(pb, name).array
                if want is None:
                    assert not getattr(pa, name).has_data()
                    continue
                assert_same(getattr(pa, name).array, want)
                compared += 1
    assert compared >= 3


def _numeric_columns_match(got, want):
    assert got.dtype.names[: len(want.dtype.names)] == want.dtype.names
    assert list(got["cellid"]) == list(want["cellid"])
    for col in want.dtype.names:
        if want[col].dtype.kind == "f":
            assert_same(got[col].astype(float), want[col])


@pytest.mark.parametrize("case", list(CASES))
def test_stress_period_lists_match_flopy(runs, case):
    a, b = _load(runs, case)
    compared = 0
    for ma, mb in _models(a, b):
        for pa in ma.packagelist:
            if "stress_period_data" not in pa._variables():
                continue
            got = pa.stress_period_data.get_data()
            want = mb.get_package(pa.filename).stress_period_data.get_data() or {}
            want = {k: v for k, v in want.items() if v is not None}
            assert list(got) == list(want)
            for k in want:
                if isinstance(want[k], np.recarray) and "cellid" in want[k].dtype.names:
                    _numeric_columns_match(got[k], want[k])
                    compared += 1
    if case in ("dis", "disv", "gwt"):
        assert compared > 0


@pytest.mark.parametrize("case", list(CASES))
def test_modelgrid_matches_flopy(runs, case):
    a, b = _load(runs, case)
    for ma, mb in _models(a, b):
        ga, gb = ma.modelgrid, mb.modelgrid
        for prop in ("grid_type", "shape", "extent", "xcellcenters", "ycellcenters", "zcellcenters",
                     "xvertices", "yvertices", "top", "botm", "idomain", "area"):  # fmt: skip
            assert_same(getattr(ga, prop), getattr(gb, prop))


def _edit_write_run(sim, ws, factor):
    sim.set_sim_path(ws)
    m = sim.get_model()
    m.npf.k.set_data(m.npf.k.array * factor)
    spd = m.wel.stress_period_data.get_data()
    rows = spd[1].copy()
    rows["q"][0] = -75.0
    m.wel.stress_period_data.set_data({1: rows})
    sim.write_simulation()
    ok, _ = sim.run_simulation(silent=True)
    assert ok
    return flopy.utils.HeadFile(ws / "ex-gwf-advtidal.hds").get_alldata()


def test_edit_write_run_gives_flopys_heads(runs, scratch):
    a, b = _load(runs, "dis")
    got = _edit_write_run(a, scratch / "flors", 2.0)
    want = _edit_write_run(b, scratch / "flopy", 2.0)
    assert_same(got, want)
    before = flopy.utils.HeadFile(runs["dis"] / "ex-gwf-advtidal.hds").get_alldata()
    assert not np.array_equal(got, before)
    assert a.get_model().wel.stress_period_data.get_data(1)["q"][0] == -75.0


def test_planted_conductivity_change_is_caught(runs, scratch):
    """The same edit with a slightly different K must not give FloPy's heads."""
    a, b = _load(runs, "dis")
    got = _edit_write_run(a, scratch / "flors", 2.0 * (1 + 1e-6))
    want = _edit_write_run(b, scratch / "flopy", 2.0)
    with pytest.raises(AssertionError):
        assert_same(got, want)


def test_unbuilt_parts_raise(runs):
    with pytest.raises(NotImplementedError):
        flors.MFSimulation()
    with pytest.raises(NotImplementedError):
        flors.MFSimulation.load(sim_ws=runs["dis"], load_only=["dis"])
    sim = flors.MFSimulation.load(sim_ws=runs["dis"])
    with pytest.raises(NotImplementedError):
        sim.run_simulation(report=True)


def test_bad_value_is_refused(runs):
    sim = flors.MFSimulation.load(sim_ws=runs["dis"])
    with pytest.raises(AttributeError):
        sim.get_model().npf.not_a_variable  # noqa: B018
    with pytest.raises(ValueError):
        sim.get_model().dis.nlay.set_data("three")


def test_missing_simulation_folder_raises_file_not_found(scratch):
    with pytest.raises(FileNotFoundError):
        flors.MFSimulation.load(sim_ws=scratch / "nope")
