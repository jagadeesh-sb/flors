"""Simulations built with FloPy 3.12.0 for the flors API fixtures (see fixtures_api.py).

Each case records what FloPy produced: package names and file names, name files after a
model is removed, files written for OC records, OBS continuous blocks and TAS times, and
the file each package class writes when every argument keeps its default.
"""

import inspect
import os
import tempfile
import warnings

warnings.simplefilter("ignore")

import flopy
from flopy.mf6 import modflow


def text(ws, f):
    with open(os.path.join(ws, f)) as fh:
        return fh.read()


def new_sim(ws, name="s"):
    sim = flopy.mf6.MFSimulation(sim_name=name, sim_ws=ws, write_headers=False)
    flopy.mf6.ModflowTdis(sim)
    return sim


def naming(ws):
    sim = new_sim(ws)
    flopy.mf6.ModflowIms(sim)
    gwf = flopy.mf6.ModflowGwf(sim, modelname="m")
    pk = [flopy.mf6.ModflowGwfdis(gwf)]
    for i in range(3):
        pk.append(flopy.mf6.ModflowGwfchd(gwf, stress_period_data=[((0, 0, i), 1.0)]))
    pk.append(flopy.mf6.ModflowGwfwel(gwf, stress_period_data=[((0, 1, 1), -1.0)]))
    pk.append(flopy.mf6.ModflowGwfwel(gwf, pname="mywel",
                                      stress_period_data=[((0, 1, 0), -1.0)]))
    pk.append(flopy.mf6.ModflowGwfrcha(gwf))
    flopy.mf6.ModflowGwf(sim, modelname="m2")
    ims2 = flopy.mf6.ModflowIms(sim)
    sim.write_simulation(silent=True)
    names = [[p.package_name, p.filename] for p in pk]
    return {"packages": names, "second_ims": ims2.filename, "nam": text(ws, "m.nam")}


def remove_model(ws):
    sim = new_sim(ws)
    a = flopy.mf6.ModflowGwf(sim, modelname="a")
    b = flopy.mf6.ModflowGwf(sim, modelname="b")
    c = flopy.mf6.ModflowGwf(sim, modelname="c")
    for m in (a, b, c):
        flopy.mf6.ModflowGwfdis(m, nrow=1, ncol=1)
    ims = flopy.mf6.ModflowIms(sim)
    sim.register_ims_package(ims, ["a", "b", "c"])
    row = [((0, 0, 0), (0, 0, 0), 1, 0.5, 0.5, 1.0)]
    flopy.mf6.ModflowGwfgwf(sim, exgtype="GWF6-GWF6", exgmnamea="a", exgmnameb="b",
                            nexg=1, exchangedata=row, filename="ab.gwfgwf")
    flopy.mf6.ModflowGwfgwf(sim, exgtype="GWF6-GWF6", exgmnamea="a", exgmnameb="c",
                            nexg=1, exchangedata=row, filename="ac.gwfgwf")
    sim.remove_model("b")
    sim.write_simulation(silent=True)
    return {"mfsim": text(ws, "mfsim.nam"), "models": sim.model_names}


def rename(ws):
    sim = new_sim(ws)
    gwf = flopy.mf6.ModflowGwf(sim, modelname="m")
    flopy.mf6.ModflowGwfdis(gwf)
    flopy.mf6.ModflowGwfchd(gwf, stress_period_data=[((0, 0, 0), 1.0)])
    flopy.mf6.ModflowGwfchd(gwf, stress_period_data=[((0, 0, 1), 1.0)])
    flopy.mf6.ModflowGwfchd(gwf, stress_period_data=[((0, 1, 1), 1.0)])
    flopy.mf6.ModflowGwfnpf(gwf)
    gwf.rename_all_packages("new")
    return {"files": [p.filename for p in gwf.packagelist], "nam": gwf.name_file.filename}


def oc(ws):
    sim = new_sim(ws)
    gwf = flopy.mf6.ModflowGwf(sim, modelname="m")
    flopy.mf6.ModflowGwfoc(
        gwf,
        head_filerecord=["m.hds"],
        budget_filerecord="m.cbc",
        headprintrecord=[("COLUMNS", 10, "WIDTH", 15, "DIGITS", 6, "GENERAL")],
        saverecord={0: [("HEAD", "ALL"), ("BUDGET", "LAST")], 2: [("HEAD", "FREQUENCY", 2)]},
        printrecord=[("BUDGET", "ALL")],
    )
    sim.write_simulation(silent=True)
    return text(ws, "m.oc")


def obs_and_tas(ws):
    sim = new_sim(ws)
    gwf = flopy.mf6.ModflowGwf(sim, modelname="m")
    flopy.mf6.ModflowGwfdis(gwf, nrow=2, ncol=2)
    flopy.mf6.ModflowUtlobs(
        gwf,
        filename="m.obs",
        digits=10,
        continuous={
            "heads.csv": [("h1", "HEAD", (0, 0, 0)), ("h2", "HEAD", (0, 1, 1))],
            "drawdown.csv": [("d1", "DRAWDOWN", (0, 1, 0))],
        },
    )
    rch = flopy.mf6.ModflowGwfrcha(gwf, recharge="TIMEARRAYSERIES rcharray")
    rch.tas.initialize(
        filename="m.rch.tas",
        tas_array={0.0: 0.002, 0.5: 0.003, 2.25: 0.001},
        time_series_namerecord="rcharray",
        interpolation_methodrecord="linear",
    )
    sim.write_simulation(silent=True)
    return {"obs": text(ws, "m.obs"), "tas": text(ws, "m.rch.tas")}


LOOKUP_KEYS = ["rch-zone_2", "rch", "RIV", "ex-gwf-advtidal.evt", "rch-z", "obs", "sto",
               "OBS_1", "nothing"]


def lookups(ws):
    """FloPy's get_package answers on a loaded example: file names, None when nothing."""
    from fixtures_api import EXAMPLES

    sim = flopy.mf6.MFSimulation.load(sim_ws=str(EXAMPLES / "ex-gwf-advtidal"),
                                      verbosity_level=0)
    gwf = sim.get_model()
    got = {}
    for key in LOOKUP_KEYS:
        p = gwf.get_package(key)
        got[key] = None if p is None else [q.filename for q in (p if isinstance(p, list) else [p])]
    return {"get": got}


def grids(ws):
    """DIS, DISV and DISU models with offsets and rotations, written, loaded again and read
    back through FloPy's modelgrid; the package text goes with each grid."""
    from fixtures_api import grid_fixture
    from flopy.utils.gridutil import get_disu_kwargs, get_disv_kwargs

    delr, delc = [10.0, 20.0, 15.0, 5.0], [8.0, 12.0, 4.0]
    top, botm = 50.0, [30.0, 10.0]
    sim = new_sim(ws)
    gwf = flopy.mf6.ModflowGwf(sim, modelname="s")
    flopy.mf6.ModflowGwfdis(gwf, nlay=2, nrow=3, ncol=4, delr=delr, delc=delc, top=top,
                            botm=botm, xorigin=1234.5, yorigin=-250.25, angrot=30.0,
                            idomain=[[[1, 1, 0, 1]] * 3, [[1] * 4] * 3])
    import numpy as np

    kv = get_disv_kwargs(2, 3, 4, np.array(delr), np.array(delc), top, np.array(botm))
    gwv = flopy.mf6.ModflowGwf(sim, modelname="v")
    flopy.mf6.ModflowGwfdisv(gwv, xorigin=10.0, yorigin=20.0, angrot=-15.0, **kv)
    ku = get_disu_kwargs(1, 3, 4, np.array(delr), np.array(delc), top,
                         np.array([botm[0]]), return_vertices=True)
    gwu = flopy.mf6.ModflowGwf(sim, modelname="u")
    flopy.mf6.ModflowGwfdisu(gwu, xorigin=-5.0, yorigin=7.5, angrot=45.0, **ku)
    ims = flopy.mf6.ModflowIms(sim)
    sim.register_ims_package(ims, ["s", "v", "u"])
    sim.write_simulation(silent=True)
    back = flopy.mf6.MFSimulation.load(sim_ws=ws, verbosity_level=0)
    out = {}
    for name, ext in (("s", "dis"), ("v", "disv"), ("u", "disu")):
        out[name] = {"component": f"gwf-{ext}", "text": text(ws, f"{name}.{ext}"),
                     "grid": grid_fixture(back.get_model(name), values=True)}
    return out


# FloPy arguments that name the parent or the file, not package data.
NOT_DATA = {"model", "simulation", "loading_package", "filename", "pname", "parent_file",
            "exgtype", "exgmnamea", "exgmnameb", "kwargs"}


def defaults(ws):
    """The file each model package class writes when its data arguments keep defaults."""
    sim = new_sim(ws)
    models = {t: getattr(flopy.mf6, f"Modflow{t.capitalize()}")(sim, modelname=t)
              for t in ("gwf", "gwt", "gwe", "prt")}
    out, errors = {}, {}
    for name in sorted(dir(modflow)):
        cls = getattr(modflow, name)
        if not inspect.isclass(cls) or not hasattr(cls, "dfn_file_name"):
            continue
        comp = cls.dfn_file_name[:-4]
        mtype = comp.split("-")[0]
        sig = inspect.signature(cls.__init__)
        has = [p for p, v in sig.parameters.items()
               if p not in NOT_DATA and v.default not in (None, inspect._empty)]
        if not has:
            continue
        fname = f"defaults.{comp}"
        try:
            if comp == "sim-tdis":
                pkg = sim.tdis
                fname = pkg.filename
            elif mtype in models:
                cls(models[mtype], filename=fname)
            else:
                errors[comp] = "needs a parent package or exchange"
                continue
        except Exception as e:  # noqa: BLE001
            errors[comp] = f"{type(e).__name__}: {e}"[:200]
            continue
        out[comp] = fname
    sim.write_simulation(silent=True)
    files = {}
    for comp, fname in out.items():
        try:
            files[comp] = text(ws, fname)
        except OSError as e:
            errors[comp] = f"not written: {e}"[:200]
    return {"files": files, "errors": errors}


def build():
    res = {}
    for key, fn in (("naming", naming), ("remove_model", remove_model), ("rename", rename),
                    ("oc", oc), ("obs_tas", obs_and_tas), ("grids", grids),
                    ("lookups", lookups),
                    ("defaults", defaults)):
        with tempfile.TemporaryDirectory() as ws:
            res[key] = fn(ws)
    return res
