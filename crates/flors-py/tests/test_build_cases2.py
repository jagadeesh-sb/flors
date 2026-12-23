"""Build scripts written for the build tests (see test_build_cases.py): flow and
transport, a vertex grid, heat transport, every argument form, an exchange, and child
packages changed after their parent was built. This file holds no tests."""

import numpy as np


def gwt(fp, ws, mf6, fault=1.0):
    """A one-row flow and transport model in the style of MT3DMS problem 1: two models,
    two solutions, ``register_ims_package`` and a GWF6-GWT6 exchange."""
    sim = fp.mf6.MFSimulation(sim_name="mt1", sim_ws=ws, exe_name=mf6)
    fp.mf6.ModflowTdis(sim, nper=1, perioddata=[(2000.0, 20, 1.0)], time_units="days")
    gwf = fp.mf6.ModflowGwf(sim, modelname="flow", save_flows=True)
    ims_f = fp.mf6.ModflowIms(
        sim,
        pname="ims-flow",
        filename="flow.ims",
        outer_dvclose=1e-8,
        inner_dvclose=1e-8,
        linear_acceleration="CG",
    )
    sim.register_ims_package(ims_f, [gwf.name])
    fp.mf6.ModflowGwfdis(gwf, nlay=1, nrow=1, ncol=101, delr=10.0, delc=1.0, top=0.0, botm=-1.0)
    fp.mf6.ModflowGwfnpf(
        gwf, save_specific_discharge=True, save_saturation=True, icelltype=0, k=1.0
    )
    fp.mf6.ModflowGwfic(gwf, strt=1.0)
    fp.mf6.ModflowGwfchd(
        gwf,
        auxiliary="CONCENTRATION",
        pname="CHD-1",
        stress_period_data=[[(0, 0, 0), 1.0, 1.0 * fault], [(0, 0, 100), 0.0, 0.0]],
    )
    fp.mf6.ModflowGwfoc(
        gwf,
        head_filerecord="flow.hds",
        budget_filerecord="flow.cbc",
        saverecord=[("HEAD", "ALL"), ("BUDGET", "ALL")],
    )
    tr = fp.mf6.ModflowGwt(sim, modelname="trans", save_flows=True)
    ims_t = fp.mf6.ModflowIms(
        sim,
        pname="ims-trans",
        filename="trans.ims",
        linear_acceleration="BICGSTAB",
        outer_maximum=50,
    )
    sim.register_ims_package(ims_t, [tr.name])
    fp.mf6.ModflowGwtdis(tr, nlay=1, nrow=1, ncol=101, delr=10.0, delc=1.0, top=0.0, botm=-1.0)
    fp.mf6.ModflowGwtic(tr, strt=0.0)
    fp.mf6.ModflowGwtadv(tr, scheme="UPSTREAM")
    fp.mf6.ModflowGwtdsp(tr, xt3d_off=True, alh=10.0, ath1=1.0)
    fp.mf6.ModflowGwtmst(
        tr,
        porosity=0.25,
        first_order_decay=True,
        decay=0.0005,
        decay_sorbed=0.0005,
        sorption="linear",
        bulk_density=1.6,
        distcoef=0.1,
    )
    fp.mf6.ModflowGwtssm(tr, sources=[("CHD-1", "AUX", "CONCENTRATION")])
    fp.mf6.ModflowGwtoc(
        tr,
        budget_filerecord="trans.cbc",
        concentration_filerecord="trans.ucn",
        saverecord=[("CONCENTRATION", "ALL"), ("BUDGET", "LAST")],
        printrecord=[("BUDGET", "LAST")],
    )
    fp.mf6.ModflowGwfgwt(sim, exgtype="GWF6-GWT6", exgmnamea="flow", exgmnameb="trans")
    return sim


def _mesh(n, size):
    """Vertices and cell2d rows of an n x n square mesh, for DISV."""
    xs = np.linspace(0.0, size, n + 1)
    verts = [(i * (n + 1) + j, xs[j], xs[n - i]) for i in range(n + 1) for j in range(n + 1)]
    cells = []
    for i in range(n):
        for j in range(n):
            iv = [
                i * (n + 1) + j,
                i * (n + 1) + j + 1,
                (i + 1) * (n + 1) + j + 1,
                (i + 1) * (n + 1) + j,
            ]
            cx, cy = (xs[j] + xs[j + 1]) / 2, (xs[n - i] + xs[n - i - 1]) / 2
            cells.append((i * n + j, cx, cy, 4, *iv))
    return verts, cells


def disv(fp, ws, mf6, fault=1.0):
    """A two-layer vertex grid, transient, with a well given in spread cell-id form."""
    n = 8
    verts, cells = _mesh(n, 800.0)
    sim = fp.mf6.MFSimulation(sim_name="vx", sim_ws=ws, exe_name=mf6)
    fp.mf6.ModflowTdis(sim, nper=2, perioddata=[(1.0, 1, 1.0), (100.0, 4, 1.2)])
    fp.mf6.ModflowIms(sim, complexity="MODERATE")
    gwf = fp.mf6.ModflowGwf(sim, modelname="vx", save_flows=True)
    fp.mf6.ModflowGwfdisv(
        gwf,
        nlay=2,
        ncpl=n * n,
        nvert=len(verts),
        top=10.0,
        botm=[-10.0, -30.0],
        vertices=verts,
        cell2d=cells,
    )
    fp.mf6.ModflowGwfnpf(gwf, icelltype=[1, 0], k=[5.0, 1.0 * fault], k33=0.5)
    fp.mf6.ModflowGwfsto(
        gwf, iconvert=[1, 0], ss=1e-5, sy=0.2, steady_state={0: True}, transient={1: True}
    )
    fp.mf6.ModflowGwfic(gwf, strt=5.0)
    edge = [(0, i * n) for i in range(n)]
    fp.mf6.ModflowGwfchd(gwf, stress_period_data=[(c, 5.0) for c in edge])
    fp.mf6.ModflowGwfwel(gwf, stress_period_data={1: [(1, n * n // 2 + n // 2, -150.0)]})
    fp.mf6.ModflowGwfrch(gwf, stress_period_data=[((0, c), 0.001) for c in range(n * n)])
    fp.mf6.ModflowUtlobs(
        gwf,
        digits=12,
        continuous={
            "vx.obs.csv": [("h1", "HEAD", (0, 10)), ("h2", "HEAD", (1, 27))],
            ("vx.obs.bin", "binary"): [("d1", "DRAWDOWN", (1, 27))],
        },
    )
    fp.mf6.ModflowGwfoc(
        gwf,
        head_filerecord="vx.hds",
        budget_filerecord="vx.cbc",
        saverecord={
            0: [("HEAD", "LAST"), ("BUDGET", "LAST")],
            1: [("HEAD", "ALL"), ("BUDGET", "ALL")],
        },
    )
    return sim


def gwe(fp, ws, mf6, fault=1.0):
    """One row of flow carrying heat: GWE with advection, conduction, storage and a
    constant temperature, and a GWF6-GWE6 exchange."""
    sim = fp.mf6.MFSimulation(sim_name="heat", sim_ws=ws, exe_name=mf6)
    fp.mf6.ModflowTdis(sim, nper=1, perioddata=[(10.0, 10, 1.0)])
    gwf = fp.mf6.ModflowGwf(sim, modelname="gwf")
    ims = fp.mf6.ModflowIms(sim, pname="ims-gwf", filename="gwf.ims")
    sim.register_ims_package(ims, ["gwf"])
    grid = {"nlay": 1, "nrow": 1, "ncol": 50, "delr": 1.0, "delc": 1.0, "top": 1.0, "botm": 0.0}
    fp.mf6.ModflowGwfdis(gwf, **grid)
    fp.mf6.ModflowGwfnpf(gwf, k=10.0)
    fp.mf6.ModflowGwfic(gwf, strt=1.0)
    fp.mf6.ModflowGwfchd(
        gwf,
        auxiliary=["TEMPERATURE"],
        pname="CHD-1",
        stress_period_data=[((0, 0, 0), 1.0, 20.0), ((0, 0, 49), 0.9, 10.0)],
    )
    fp.mf6.ModflowGwfoc(gwf, budget_filerecord="gwf.cbc", saverecord=[("BUDGET", "ALL")])
    gwe_m = fp.mf6.ModflowGwe(sim, modelname="gwe", save_flows=True)
    ims2 = fp.mf6.ModflowIms(
        sim, pname="ims-gwe", filename="gwe.ims", linear_acceleration="BICGSTAB"
    )
    sim.register_ims_package(ims2, ["gwe"])
    fp.mf6.ModflowGwedis(gwe_m, **grid)
    fp.mf6.ModflowGweic(gwe_m, strt=10.0)
    fp.mf6.ModflowGweadv(gwe_m, scheme="TVD")
    fp.mf6.ModflowGwecnd(gwe_m, alh=0.1, ath1=0.01, ktw=0.56, kts=2.5)
    fp.mf6.ModflowGweest(
        gwe_m,
        porosity=0.3,
        heat_capacity_water=4180.0,
        density_water=1000.0,
        heat_capacity_solid=880.0,
        density_solid=2650.0,
    )
    fp.mf6.ModflowGwessm(gwe_m, sources=[["CHD-1", "AUX", "TEMPERATURE"]])
    fp.mf6.ModflowGwectp(gwe_m, stress_period_data=[((0, 0, 0), 20.0 * fault)])
    fp.mf6.ModflowGweoc(
        gwe_m,
        temperature_filerecord="gwe.ucn",
        budget_filerecord="gwe.cbc",
        saverecord=[("TEMPERATURE", "ALL"), ("BUDGET", "ALL")],
    )
    fp.mf6.ModflowGwfgwe(sim, exgtype="GWF6-GWE6", exgmnamea="gwf", exgmnameb="gwe")
    return sim


def forms(fp, ws, mf6, fault=1.0):
    """Every argument form at once: per-layer lists that mix scalars and arrays, numpy
    arrays, integer arrays, period dicts of lists, recarrays and an empty period, array
    data per period, booleans, words and records as options."""
    nlay, nrow, ncol = 3, 6, 7
    sim = fp.mf6.MFSimulation(sim_name="forms", sim_ws=ws, exe_name=mf6, maxerrors=5)
    fp.mf6.ModflowTdis(sim, nper=3, perioddata=[(1.0, 1, 1.0), (30.0, 3, 1.5), (30.0, 2, 1.0)])
    fp.mf6.ModflowIms(
        sim,
        print_option="SUMMARY",
        outer_dvclose=1e-9,
        inner_dvclose=1e-10,
        rcloserecord=[1e-6, "strict"],
        linear_acceleration="BICGSTAB",
    )
    gwf = fp.mf6.ModflowGwf(sim, modelname="forms", save_flows=True, print_input=True)
    top = 50.0 + np.arange(nrow * ncol, dtype=float).reshape(nrow, ncol) / 10.0
    mid = np.full((nrow, ncol), 20.0)
    idomain = np.ones((nlay, nrow, ncol), dtype=int)
    idomain[2, 0, 0] = 0
    fp.mf6.ModflowGwfdis(
        gwf,
        nlay=nlay,
        nrow=nrow,
        ncol=ncol,
        delr=[10.0 + i for i in range(ncol)],
        delc=12.5,
        top=top,
        botm=[30.0, mid, 0.0],
        idomain=idomain,
    )
    k = np.linspace(1.0, 5.0, nlay * nrow * ncol).reshape(nlay, nrow, ncol) * fault
    fp.mf6.ModflowGwfnpf(
        gwf, icelltype=[1, 0, 0], k=k, k33=[0.1, 0.2, 0.3], save_specific_discharge=True
    )
    fp.mf6.ModflowGwfsto(
        gwf,
        iconvert=[1, 0, 0],
        ss=1e-5,
        sy=[0.2, 0.1, 0.1],
        steady_state={0: True},
        transient={1: True},
    )
    fp.mf6.ModflowGwfic(gwf, strt=[top, top - 5.0, 40.0])
    wel = np.rec.array(
        [((2, 3, 3), -50.0, 1.0), ((1, 2, 5), -10.0, 2.0)],
        dtype=[("cellid", object), ("q", float), ("mult", float)],
    )
    fp.mf6.ModflowGwfwel(
        gwf,
        auxiliary=["mult"],
        auxmultname="mult",
        stress_period_data={0: [], 1: wel, 2: [((2, 3, 3), -25.0, 1.0)]},
    )
    fp.mf6.ModflowGwfghb(
        gwf,
        boundnames=True,
        print_flows=True,
        stress_period_data=[(0, r, 0, 49.0, 100.0, "west") for r in range(nrow)],
    )
    rch = np.full((nrow, ncol), 0.002)
    fp.mf6.ModflowGwfrcha(gwf, recharge={0: 0.001, 1: rch}, irch=1)
    fp.mf6.ModflowGwfoc(
        gwf,
        head_filerecord="forms.hds",
        budget_filerecord="forms.cbc",
        saverecord={0: [("HEAD", "ALL"), ("BUDGET", "ALL")], 2: [("HEAD", "LAST")]},
        printrecord=[("BUDGET", "LAST")],
    )
    return sim


def exg(fp, ws, mf6, fault=1.0):
    """Two flow models side by side in one solution, joined by a GWF6-GWF6 exchange whose
    rows pair the last column of the west model with the first of the east one."""
    sim = fp.mf6.MFSimulation(sim_name="exg", sim_ws=ws, exe_name=mf6)
    fp.mf6.ModflowTdis(sim, nper=1, perioddata=[(1.0, 1, 1.0)])
    nrow, ncol = 5, 6
    for name, head in (("west", 10.0), ("east", 2.0)):
        gwf = fp.mf6.ModflowGwf(sim, modelname=name, save_flows=True)
        fp.mf6.ModflowGwfdis(gwf, nlay=1, nrow=nrow, ncol=ncol, delr=10.0, delc=10.0, botm=-5.0)
        fp.mf6.ModflowGwfnpf(gwf, k=3.0 * fault if name == "east" else 3.0, save_flows=True)
        fp.mf6.ModflowGwfic(gwf, strt=5.0)
        col = 0 if name == "west" else ncol - 1
        rows = [((0, r, col), head) for r in range(nrow)]
        fp.mf6.ModflowGwfchd(gwf, stress_period_data=rows)
        fp.mf6.ModflowGwfoc(
            gwf,
            head_filerecord=f"{name}.hds",
            budget_filerecord=f"{name}.cbc",
            saverecord=[("HEAD", "ALL"), ("BUDGET", "ALL")],
        )
    fp.mf6.ModflowIms(sim, pname="ims", complexity="simple", outer_dvclose=1e-9)
    data = [((0, r, ncol - 1), (0, r, 0), 1, 5.0, 5.0, 10.0) for r in range(nrow)]
    fp.mf6.ModflowGwfgwf(
        sim,
        exgtype="GWF6-GWF6",
        exgmnamea="west",
        exgmnameb="east",
        nexg=len(data),
        exchangedata=data,
        print_flows=True,
        observations={"exg.obs.csv": [("q1", "FLOW-JA-FACE", 1), ("q5", "FLOW-JA-FACE", 5)]},
    )
    return sim


def children(fp, ws, mf6, fault=1.0):
    """Child packages changed after their parent was built: the time series given to the
    constructor replaced with ``ts.initialize``, then the observations of the same package
    changed through ``pkg.obs``."""
    sim = fp.mf6.MFSimulation(sim_name="kids", sim_ws=ws, exe_name=mf6)
    fp.mf6.ModflowTdis(sim, nper=1, perioddata=[(10.0, 5, 1.0)])
    fp.mf6.ModflowIms(sim)
    gwf = fp.mf6.ModflowGwf(sim, modelname="kids", save_flows=True)
    fp.mf6.ModflowGwfdis(gwf, nlay=1, nrow=1, ncol=10, delr=10.0, top=10.0, botm=0.0)
    fp.mf6.ModflowGwfnpf(gwf, k=1.0)
    fp.mf6.ModflowGwfic(gwf, strt=5.0)
    chd = fp.mf6.ModflowGwfchd(
        gwf,
        stress_period_data=[((0, 0, 0), "lvl"), ((0, 0, 9), 2.0)],
        timeseries={
            "time_series_namerecord": "lvl",
            "interpolation_methodrecord": "linear",
            "timeseries": [(0.0, 9.0), (10.0, 8.0)],
        },
        observations={"kids.chd.csv": [("q0", "CHD", (0, 0, 0))]},
    )
    chd.ts.initialize(
        time_series_namerecord="lvl",
        interpolation_methodrecord="linear",
        timeseries=[(0.0, 7.0 * fault), (10.0, 6.0)],
    )
    chd.obs.digits = 10
    fp.mf6.ModflowGwfoc(
        gwf,
        head_filerecord="kids.hds",
        budget_filerecord="kids.cbc",
        saverecord=[("HEAD", "ALL"), ("BUDGET", "ALL")],
    )
    return sim
