"""The generated classes against FloPy 3.12.0's: names, module paths and constructor
arguments; data read back from a built package; which solution solves which model; and
the parts that are not built yet, which must raise."""

import inspect

import flopy
import flors
import numpy as np
import pytest
from conftest import MF6, assert_same
from test_build_cases import tutorial01
from test_build_cases2 import gwt

# FloPy makes the name-file classes itself and never asks a script for them.
NAME_FILES = {"ModflowNam", "ModflowGwfnam", "ModflowGwtnam", "ModflowGwenam", "ModflowPrtnam"}


def _flopy_classes():
    return {n for n in dir(flopy.mf6) if n.startswith("Modflow")} - NAME_FILES


def _plain(value):
    """A default in a form both sides compare in: FloPy gives TDIS ``perioddata`` as a
    list of lists, flors as a tuple of tuples, with the same numbers."""
    if isinstance(value, (list, tuple)):
        return tuple(_plain(v) for v in value)
    return value


def _params(cls):
    """(name, default) of each constructor argument, in order."""
    params = inspect.signature(cls.__init__).parameters
    return [(n, _plain(p.default)) for n, p in params.items() if n != "self"]


def mismatched(ours, theirs):
    """Class names whose argument lists differ; each side maps names to lists."""
    return [n for n in sorted(theirs) if ours.get(n) != theirs[n]]


def _all_params(module):
    return {n: _params(getattr(module, n)) for n in _flopy_classes() | {"MFSimulation"}}


def test_every_flopy_class_is_there():
    names = _flopy_classes()
    assert len(names) == 103
    assert sorted(names - set(dir(flors.mf6))) == []


def test_arguments_are_flopys_in_flopys_order():
    assert mismatched(_all_params(flors.mf6), _all_params(flopy.mf6)) == []


def test_planted_argument_change_is_caught():
    ours = _all_params(flors.mf6)
    ours["ModflowGwfchd"] = [p for p in ours["ModflowGwfchd"] if p[0] != "boundnames"]
    ours["ModflowGwfdis"] = ours["ModflowGwfdis"][::-1]
    ours["ModflowGwfic"] = [(n, 2.0 if n == "strt" else d) for n, d in ours["ModflowGwfic"]]
    want = ["ModflowGwfchd", "ModflowGwfdis", "ModflowGwfic"]
    assert mismatched(ours, _all_params(flopy.mf6)) == want


def test_module_paths_are_flopys():
    import flors.mf6.modflow.mfgwfdis as dis_module

    assert flors.mf6.modflow.mftdis.ModflowTdis is flors.mf6.ModflowTdis
    assert dis_module.ModflowGwfdis is flors.mf6.ModflowGwfdis
    assert flors.mf6.modflow.mfgwf.ModflowGwf is flors.mf6.ModflowGwf
    assert flors.mf6.ModflowMvr is flors.mf6.ModflowGwfmvr


def test_built_list_reads_back_like_flopy(scratch):
    """mf6_tutorial01.py reads the CHD rows back with ``get_data(key=0)``."""
    a = tutorial01(flors, scratch / "a", MF6)
    b = tutorial01(flopy, scratch / "b", MF6)
    got = a.get_model().chd.stress_period_data.get_data(key=0)
    want = b.get_model().chd.stress_period_data.get_data(key=0)
    assert list(got["cellid"]) == list(want["cellid"])
    # FloPy keeps the whole numbers the script gave until it writes them as reals; flors
    # stores them as reals at once, as the definition types the column.
    assert_same(np.asarray(got["head"]), np.asarray(want["head"]).astype(float))
    assert [p.package_name for p in a.get_model().packagelist] == [
        p.package_name for p in b.get_model().packagelist
    ]
    assert [p.filename for p in a.get_model().packagelist] == [
        p.filename for p in b.get_model().packagelist
    ]


def _names(sim):
    """(model, package name, file name) of every model package."""
    return [
        (m, p.package_name, p.filename)
        for m in sim.model_names
        for p in sim.get_model(m).packagelist
    ]


def test_package_names_are_lower_case_as_in_flopy(scratch):
    """FloPy keeps ``pname`` in lower case: gwt() names its CHD package "CHD-1"."""
    a, b = gwt(flors, scratch / "a", MF6), gwt(flopy, scratch / "b", MF6)
    assert ("flow", "chd-1", "flow.chd") in _names(b)
    assert _names(a) == _names(b)


def _named_twice(fp, ws):
    """Two CHD packages given one name, after a WEL of another name."""
    sim = fp.mf6.MFSimulation(sim_name="n", sim_ws=ws, verbosity_level=0)
    fp.mf6.ModflowTdis(sim)
    fp.mf6.ModflowIms(sim)
    gwf = fp.mf6.ModflowGwf(sim, modelname="n")
    fp.mf6.ModflowGwfdis(gwf, nlay=1, nrow=1, ncol=3)
    fp.mf6.ModflowGwfwel(gwf, pname="w", stress_period_data=[((0, 0, 1), -1.0)])
    fp.mf6.ModflowGwfchd(gwf, pname="C", stress_period_data=[((0, 0, 0), 1.0)])
    fp.mf6.ModflowGwfchd(gwf, pname="c", stress_period_data=[((0, 0, 2), 2.0)])
    return sim


def test_a_package_given_a_name_already_there_replaces_it(scratch):
    a, b = _named_twice(flors, scratch / "a"), _named_twice(flopy, scratch / "b")
    assert _names(b) == [("n", "dis", "n.dis"), ("n", "w", "n.wel"), ("n", "c", "n.chd")]
    assert _names(a) == _names(b)
    rows = [s.get_model().chd.stress_period_data.get_data(key=0) for s in (a, b)]
    assert [list(r["cellid"]) for r in rows] == [[(0, 0, 2)]] * 2


def _solutions(sim):
    """The solution group as (file, models) rows, read from the written mfsim.nam."""
    sim.write_simulation()
    loaded = flopy.mf6.MFSimulation.load(sim_ws=str(sim.sim_path), verbosity_level=0)
    rows = loaded.name_file.solutiongroup.get_data()[0]
    return [(r[1], [m for m in r.tolist()[2:] if m is not None]) for r in rows]


def _three_models(fp, ws):
    sim = fp.mf6.MFSimulation(sim_name="s", sim_ws=ws)
    fp.mf6.ModflowTdis(sim)
    fp.mf6.ModflowGwf(sim, modelname="a")
    ims1 = fp.mf6.ModflowIms(sim, pname="one", filename="one.ims")
    fp.mf6.ModflowGwf(sim, modelname="b")
    ims2 = fp.mf6.ModflowIms(sim, pname="two", filename="two.ims")
    fp.mf6.ModflowGwf(sim, modelname="c")
    sim.register_ims_package(ims2, ["b"])
    for m in ("a", "b", "c"):
        g = sim.get_model(m)
        fp.mf6.ModflowGwfdis(g, nlay=1, nrow=1, ncol=2)
    return sim, ims1


def test_solutions_take_models_as_flopy_gives_them(scratch):
    a, _ = _three_models(flors, scratch / "a")
    b, _ = _three_models(flopy, scratch / "b")
    want = _solutions(b)
    assert want == [("one.ims", ["a", "c"]), ("two.ims", ["b"])]
    assert _solutions(a) == want


def test_planted_solution_change_is_caught(scratch):
    a, ims1 = _three_models(flors, scratch / "a")
    a.register_ims_package(ims1, ["b"])
    b, _ = _three_models(flopy, scratch / "b")
    assert _solutions(a) != _solutions(b)


def _solution_named_twice(fp, ws):
    """A second solution given the name of the first, which solves model a."""
    sim = fp.mf6.MFSimulation(sim_name="s", sim_ws=ws, verbosity_level=0)
    fp.mf6.ModflowTdis(sim)
    for m in ("a", "b"):
        fp.mf6.ModflowGwf(sim, modelname=m)
        fp.mf6.ModflowGwfdis(sim.get_model(m), nlay=1, nrow=1, ncol=2)
    sim.register_ims_package(fp.mf6.ModflowIms(sim, pname="I", filename="one.ims"), ["a"])
    sim.register_ims_package(fp.mf6.ModflowIms(sim, pname="o", filename="o.ims"), ["b"])
    fp.mf6.ModflowIms(sim, pname="i", filename="two.ims", outer_maximum=7)
    return sim


def test_a_solution_given_a_name_already_there_replaces_it(scratch):
    a, b = _solution_named_twice(flors, scratch / "a"), _solution_named_twice(flopy, scratch / "b")
    want = _solutions(b)
    assert want == [("two.ims", ["a"]), ("o.ims", ["b"])]
    assert _solutions(a) == want
    assert sorted(p.name for p in (scratch / "a").glob("*.ims")) == ["o.ims", "two.ims"]


def test_positional_arguments_bind_as_in_flopy(scratch):
    sim = flors.mf6.MFSimulation("p", "mf6", MF6, scratch)
    tdis = flors.mf6.ModflowTdis(sim, False, "DAYS")
    assert tdis.time_units.get_data().lower() == "days"


def _chd(fp, ws):
    sim = fp.mf6.MFSimulation(sim_name="c", sim_ws=ws)
    fp.mf6.ModflowTdis(sim)
    fp.mf6.ModflowIms(sim)
    gwf = fp.mf6.ModflowGwf(sim, modelname="c")
    fp.mf6.ModflowGwfdis(gwf, nlay=1, nrow=1, ncol=2)
    return fp.mf6.ModflowGwfchd(gwf, stress_period_data=[((0, 0, 0), 1.0)])


def _child_methods(chd):
    """``pkg.obs.initialize`` and the TS methods, each as its list of parameters."""
    out = {}
    for group, method in [("obs", "initialize"), ("ts", "initialize"), ("ts", "append_package")]:
        params = inspect.signature(getattr(getattr(chd, group), method)).parameters
        out[f"{group}.{method}"] = [str(p) for p in params.values()]
    return out


def test_child_methods_take_flopys_arguments(scratch):
    ours, theirs = (
        _child_methods(_chd(flors, scratch / "a")),
        _child_methods(_chd(flopy, scratch / "b")),
    )
    assert mismatched(ours, theirs) == []
    ours["ts.initialize"] = ours["ts.initialize"][1:]
    assert mismatched(ours, theirs) == ["ts.initialize"]


def test_child_initialize_binds_positional_arguments_as_flopy(scratch):
    got = []
    for fp in (flors, flopy):
        chd = _chd(fp, scratch / fp.__name__)
        chd.obs.initialize(7, True, {"c.csv": [("q", "CHD", (0, 0, 0))]})
        chd.ts.initialize("s", "linear", None, None, None, [(0.0, 1.0), (1.0, 2.0)])
        got.append((chd.obs.digits.get_data(), chd.ts.filename))
    assert got[0] == got[1] == (7, "c.chd.ts")


def test_unbuilt_parts_raise(scratch):
    sim = flors.mf6.MFSimulation(sim_ws=scratch)
    flors.mf6.ModflowTdis(sim)
    gwf = flors.mf6.ModflowGwf(sim, modelname="m")
    flors.mf6.ModflowGwfdis(gwf, nlay=1, nrow=2, ncol=2)
    unbuilt = [
        lambda: flors.mf6.ModflowGwfnpf(gwf, k={"data": 1.0, "factor": 2.0}),
        lambda: flors.mf6.ModflowGwfnpf(gwf, perioddata=[(0, "k", 1.0)]),
        lambda: flors.mf6.ModflowGwfic(gwf, loading_package=True),
        lambda: flors.mf6.ModflowGwf(sim, modelname="sub", model_rel_path="sub"),
        lambda: flors.mf6.ModflowUtlts(gwf.dis),
        lambda: flors.mf6.MFSimulation(hpc_data={"filename": "x.hpc"}),
        lambda: flors.mf6.ModflowIms(flors.MFSimulation.load(sim_ws=_written(sim))),
    ]
    for make in unbuilt:
        with pytest.raises(NotImplementedError):
            make()
    with pytest.raises(TypeError):
        flors.mf6.ModflowGwfic(gwf, not_an_argument=1.0)
    with pytest.raises(ValueError):
        flors.mf6.MFSimulation(version="mf2005")


def _written(sim):
    sim.write_simulation()
    return sim.sim_path
