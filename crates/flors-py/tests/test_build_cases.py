"""Model build scripts run twice by the build tests, once with FloPy 3.12.0 and once with
flors (``fp`` is either module). The first four are FloPy's own documentation scripts,
copied from .docs/Notebooks of the FloPy 3.12.0 tag with only the workspace and program
changed and the plotting and printing left out: mf6_tutorial01.py, mf6_data_tutorial01.py,
mf6_data_tutorial02.py and mf6_data_tutorial03.py. The others were written for these
tests: flow and transport (GWT), a vertex grid (DISV), heat transport (GWE), and every
argument form the build accepts. ``fault`` changes one value, for the planted-fault
tests. This file holds no tests."""

import numpy as np


def tutorial01(fp, ws, mf6, fault=1.0):
    """mf6_tutorial01.py: unconfined steady flow with a well, 10 x 101 x 101 cells."""
    h1, Nlay, N, L, H, k, q = 100, 10, 101, 400.0, 50.0, 1.0, -1000.0 * fault
    name = "tutorial01_mf6"
    sim = fp.mf6.MFSimulation(sim_name=name, exe_name=mf6, version="mf6", sim_ws=ws)
    fp.mf6.ModflowTdis(sim, pname="tdis", time_units="DAYS", nper=1, perioddata=[(1.0, 1, 1.0)])
    fp.mf6.ModflowIms(sim, pname="ims", complexity="SIMPLE", linear_acceleration="BICGSTAB")
    model_nam_file = f"{name}.nam"
    gwf = fp.mf6.ModflowGwf(
        sim,
        modelname=name,
        model_nam_file=model_nam_file,
        save_flows=True,
        newtonoptions="NEWTON UNDER_RELAXATION",
    )
    bot = np.linspace(-H / Nlay, -H, Nlay)
    delrow = delcol = L / (N - 1)
    fp.mf6.ModflowGwfdis(
        gwf, nlay=Nlay, nrow=N, ncol=N, delr=delrow, delc=delcol, top=0.0, botm=bot
    )
    start = h1 * np.ones((Nlay, N, N))
    fp.mf6.ModflowGwfic(gwf, pname="ic", strt=start)
    fp.mf6.ModflowGwfnpf(gwf, icelltype=1, k=k)
    chd_rec = []
    layer = 0
    for row_col in range(N):
        chd_rec.append(((layer, row_col, 0), h1))
        chd_rec.append(((layer, row_col, N - 1), h1))
        if row_col != 0 and row_col != N - 1:
            chd_rec.append(((layer, 0, row_col), h1))
            chd_rec.append(((layer, N - 1, row_col), h1))
    fp.mf6.ModflowGwfchd(gwf, stress_period_data=chd_rec)
    wel_rec = [(Nlay - 1, int(N / 4), int(N / 4), q)]
    fp.mf6.ModflowGwfwel(gwf, stress_period_data=wel_rec)
    fp.mf6.ModflowGwfoc(
        gwf,
        saverecord=[("HEAD", "ALL"), ("BUDGET", "ALL")],
        head_filerecord=[f"{name}.hds"],
        budget_filerecord=[f"{name}.cbb"],
        printrecord=[("HEAD", "LAST")],
    )
    return sim


def data01(fp, ws, mf6, fault=1.0):
    """mf6_data_tutorial01.py: a 3 x 4 x 5 model built mostly from defaults."""
    name = "tutorial01"
    sim = fp.mf6.MFSimulation(sim_name=name, sim_ws=ws, exe_name=mf6)
    fp.mf6.ModflowTdis(sim, nper=10, perioddata=[[365.0, 1, 1.0] for _ in range(10)])
    fp.mf6.ModflowIms(sim)
    gwf = fp.mf6.ModflowGwf(sim, modelname=name, save_flows=True)
    botm = [30.0, 20.0, 10.0]
    fp.mf6.ModflowGwfdis(gwf, nlay=3, nrow=4, ncol=5, top=50.0, botm=botm)
    fp.mf6.ModflowGwfic(gwf)
    fp.mf6.ModflowGwfnpf(gwf, save_specific_discharge=True)
    fp.mf6.ModflowGwfchd(gwf, stress_period_data=[[(0, 0, 0), 1.0 * fault], [(2, 3, 4), 0.0]])
    fp.mf6.ModflowGwfoc(
        gwf,
        budget_filerecord=f"{name}.bud",
        head_filerecord=f"{name}.hds",
        saverecord=[("HEAD", "ALL"), ("BUDGET", "ALL")],
    )
    return sim


def _data_base(fp, ws, mf6, name):
    """The part mf6_data_tutorial02.py and 03 share: TDIS, IMS, DIS, IC and NPF."""
    sim = fp.mf6.MFSimulation(sim_name=name, exe_name=mf6, version="mf6", sim_ws=ws)
    tdis_rc = [(1.0, 1, 1.0), (10.0, 5, 1.0), (10.0, 5, 1.0), (10.0, 1, 1.0)]
    fp.mf6.modflow.mftdis.ModflowTdis(sim, time_units="DAYS", nper=4, perioddata=tdis_rc)
    gwf = fp.mf6.ModflowGwf(sim, modelname=name, model_nam_file=f"{name}.nam")
    fp.mf6.modflow.mfims.ModflowIms(sim, pname="ims", complexity="SIMPLE")
    bot = np.linspace(-3.0, -50.0 / 3.0, 3)
    delrow = delcol = 4.0
    fp.mf6.modflow.mfgwfdis.ModflowGwfdis(
        gwf,
        pname="dis",
        nogrb=True,
        nlay=3,
        nrow=101,
        ncol=101,
        delr=delrow,
        delc=delcol,
        top=0.0,
        botm=bot,
    )
    fp.mf6.modflow.mfgwfic.ModflowGwfic(gwf, strt=50.0)
    fp.mf6.modflow.mfgwfnpf.ModflowGwfnpf(
        gwf, save_flows=True, icelltype=[1, 0, 0], k=[5.0, 0.1, 4.0], k33=[0.5, 0.005, 0.1]
    )
    return sim, gwf


def data02(fp, ws, mf6, fault=1.0):
    """mf6_data_tutorial02.py: GHB with boundnames and observations, given to the
    constructor, removed, and given again with ``obs.initialize``."""
    sim, gwf = _data_base(fp, ws, mf6, "tutorial02_mf6_data")
    ghb_spd, ghb_period = {}, []
    for layer, cond in zip(range(1, 3), [15.0 * fault, 1500.0]):
        for row in range(15):
            ghb_period.append(((layer, row, 9), 1.0, cond, "Estuary-L2"))
    ghb_spd[0] = ghb_period
    ghb_obs = {
        ("ghb_obs.csv", "binary"): [
            ("ghb-2-6-10", "GHB", (1, 5, 9)),
            ("ghb-3-6-10", "GHB", (2, 5, 9)),
        ],
        "ghb_flows.csv": [("Estuary2", "GHB", "Estuary-L2"), ("Estuary3", "GHB", "Estuary-L3")],
    }
    ghb = fp.mf6.modflow.mfgwfghb.ModflowGwfghb(
        gwf,
        print_input=True,
        print_flows=True,
        save_flows=True,
        boundnames=True,
        observations=ghb_obs,
        pname="ghb",
        maxbound=30,
        stress_period_data=ghb_spd,
    )
    ghb.obs.print_input = True
    gwf.remove_package("ghb")
    ghb = fp.mf6.modflow.mfgwfghb.ModflowGwfghb(
        gwf,
        print_input=True,
        print_flows=True,
        save_flows=True,
        boundnames=True,
        maxbound=30,
        stress_period_data=ghb_spd,
        pname="ghb",
    )
    ghb.obs.initialize(
        filename="child_pkgs_test.ghb.obs", digits=9, print_input=True, continuous=ghb_obs
    )
    return sim


def data03(fp, ws, mf6, fault=1.0):
    """mf6_data_tutorial03.py: GHB heads from time series, given to the constructor,
    removed, and given again with ``ts.initialize`` and ``ts.append_package``."""
    sim, gwf = _data_base(fp, ws, mf6, "tutorial03_mf6_data")
    ts_data = [(float(n / 11.73), float(n / 60.0) * fault) for n in range(365)]
    ghb_period = []
    for layer, cond in zip(range(1, 3), [15.0, 1500.0]):
        for row in range(15):
            ghb_period.append(((layer, row, 9), "tides", cond, "Estuary-L2"))
    ts_dict = {
        "filename": "tides.ts",
        "time_series_namerecord": "tide",
        "timeseries": ts_data,
        "interpolation_methodrecord": "linearend",
        "sfacrecord": 1.1,
    }
    ghb = fp.mf6.modflow.mfgwfghb.ModflowGwfghb(
        gwf,
        print_input=True,
        print_flows=True,
        save_flows=True,
        boundnames=True,
        timeseries=ts_dict,
        pname="ghb",
        maxbound=30,
        stress_period_data={0: ghb_period},
    )
    ghb.ts.time_series_namerecord = "tides"
    gwf.remove_package("ghb")
    ghb_period = []
    for layer, cond in zip(range(1, 3), [15.0, 1500.0]):
        for row in range(15):
            series = "tides" if row < 10 else "wl"
            ghb_period.append(((layer, row, 9), series, cond, "Estuary-L2"))
    ts_data2 = [(float(1.0 + (n / 12.01)), float(n / 60.0)) for n in range(365)]
    ts_data3 = [(float(10.0 + (n / 12.01)), float(n / 60.0)) for n in range(365)]
    ghb = fp.mf6.modflow.mfgwfghb.ModflowGwfghb(
        gwf,
        print_input=True,
        print_flows=True,
        save_flows=True,
        boundnames=True,
        pname="ghb",
        maxbound=30,
        stress_period_data={0: ghb_period},
    )
    ghb.ts.initialize(
        filename="tides.ts",
        timeseries=ts_data,
        time_series_namerecord="tides",
        interpolation_methodrecord="linearend",
        sfacrecord=1.1,
    )
    ghb.ts.append_package(
        filename="wls.ts",
        timeseries=ts_data2,
        time_series_namerecord="wl",
        interpolation_methodrecord="stepwise",
        sfacrecord=1.2,
    )
    ghb.ts.append_package(
        filename="wls2.ts",
        timeseries=ts_data3,
        time_series_namerecord="wl2",
        interpolation_methodrecord="stepwise",
        sfacrecord=1.3,
    )
    return sim
