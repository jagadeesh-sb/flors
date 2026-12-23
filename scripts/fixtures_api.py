"""Build the FloPy reference fixtures for the flors simulation, model and package API.

Every simulation folder of the official MODFLOW 6 examples (in runall.bat order) is
loaded with FloPy 3.12.0 straight from the examples folder (nothing is written there).
For each model the script saves FloPy's package names, its modelgrid, its modeltime and
the output files its `output` accessors name. A few FloPy-built simulations add package
naming, solution names, model removal, OC records and dfn defaults. Results go to
crates/flors/tests/fixtures/api/*.json, read by crates/flors/tests/api.rs.

Large arrays are stored as the word-wise FNV-1a hash used by the reader fixtures, so equal
hashes mean bit-identical values. A FloPy failure is saved in the fixture as an "error"
entry instead of stopping the run, so the handlers catch every exception type.

Usage: python scripts/fixtures_api.py [--examples DIR] [--jobs N] [--only TEXT]
"""

import argparse
import json
import math
import struct
import warnings
from multiprocessing import Pool
from pathlib import Path

warnings.simplefilter("ignore")

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates" / "flors" / "tests" / "fixtures" / "api"
EXAMPLES = Path(r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64\examples")
MASK = (1 << 64) - 1


def fnv(words):
    """Word-wise FNV-1a over 64-bit words; matches `fnv` in the Rust fixtures."""
    h = 0xCBF29CE484222325
    for w in words:
        h = ((h ^ w) * 0x100000001B3) & MASK
    return f"{h:016x}"


def fword(x):
    x = float(x)
    if math.isnan(x):
        return 0x7FF8000000000000
    return struct.unpack("<Q", struct.pack("<d", x))[0]


def hash_floats(values):
    return fnv(fword(v) for v in values)


def flat(a):
    """Every number of an array or a ragged list of lists, in order."""
    if a is None:
        return None
    if isinstance(a, np.ndarray) and a.dtype != object:
        return [float(v) for v in a.ravel().tolist()]
    out = []
    for item in a:
        if isinstance(item, (list, tuple, np.ndarray)):
            out.extend(flat(item))
        else:
            out.append(float(item))
    return out


def hashed(a):
    v = flat(a)
    return None if v is None else {"n": len(v), "hash": hash_floats(v)}


def plain(x):
    """JSON-ready copy of FloPy data: tuples to lists, numpy scalars to Python."""
    if isinstance(x, (list, tuple, np.ndarray, np.record)):
        return [plain(v) for v in x]
    if isinstance(x, np.integer):
        return int(x)
    if isinstance(x, (float, np.floating)):
        # FloPy fills absent boundnames with NaN, which JSON has no word for.
        return None if math.isnan(x) else float(x)
    if isinstance(x, np.bool_):
        return bool(x)
    if isinstance(x, bytes):
        return x.decode()
    return x


# Coordinates of a rotated grid go through sin and cos, which differ in the last digit
# between C libraries, so the built grids keep their values as well as the hash.
COORDS = ("xcellcenters", "ycellcenters", "xvertices", "yvertices", "extent")


def grid_fixture(model, values=False):
    g = model.modelgrid
    out = {"grid_type": g.grid_type}
    for key in ("xoffset", "yoffset", "angrot", "nnodes", "nlay", "ncpl"):
        out[key] = plain(getattr(g, key, None))
    for key in ("xcellcenters", "ycellcenters", "xvertices", "yvertices", "top", "botm",
                "idomain", "extent", "zcellcenters"):
        try:
            out[key] = hashed(getattr(g, key))
            if values and key in COORDS:
                out[key]["values"] = flat(getattr(g, key))
        except Exception as e:  # noqa: BLE001 - some need cell2d; record which
            out[key] = {"error": type(e).__name__}
    return out


def time_fixture(model):
    t = model.modeltime
    return {
        "nper": int(t.nper),
        "perlen": [float(v) for v in t.perlen],
        "nstp": [int(v) for v in t.nstp],
        "tsmult": [float(v) for v in t.tsmult],
        "time_units": t.time_units,
        "steady_state": None if t.steady_state is None else [bool(v) for v in t.steady_state],
        "totim": hashed(t.totim),
        "pertim": hashed(t.pertim),
        "tslen": hashed(t.tslen),
        "kper_kstp": hashed([v for k in t.kper_kstp for v in k]),
        "last_totim": float(t.totim[-1]),
    }


def file_names(data):
    """File names held by an output attribute: None, a list, or FloPy record data."""
    if data is None:
        return None
    if isinstance(data, str):
        return [data]
    names = []
    for item in data:
        while isinstance(item, (list, tuple, np.ndarray, np.record)):
            item = item[0]
        names.append(str(item))
    return names


def output_fixture(obj):
    """Methods and file names of FloPy's MF6Output for a model or a package."""
    try:
        out = obj.output
    except Exception as e:  # noqa: BLE001
        return {"error": type(e).__name__}
    methods = list(out.methods() or [])
    res = {"methods": methods}
    for attr in ("_lst", "_budget", "_budgetcsv", "_obs", "_csv"):
        if hasattr(out, attr):
            v = getattr(out, attr)
            res[attr.strip("_")] = [v] if attr == "_lst" else file_names(v)
    for m in methods:
        name = m[:-2]
        if name in ("list", "budget", "budgetcsv", "zonebudget", "obs", "csv",
                    "package_convergence"):
            continue
        fn = getattr(type(out), name, None)
        if fn is not None and getattr(fn, "__defaults__", None):
            res["layer_" + name] = fn.__defaults__[0]
    return res


# Examples whose stress-period lists are saved in full: structured, vertex and unstructured
# cell ids, boundnames and time-series names, and keystring rows.
PERIOD_CASES = {"ex-gwf-twri01", "ex-gwf-advtidal", "ex-gwf-u1disv", "ex-gwf-rad-disu",
                "ex-gwf-lak-p01", "ex-gwf-maw-p01a"}


def period_fixture(m):
    """FloPy's `get_data()` dictionaries of every transient list, keyed by period."""
    res = []
    for p in m.packagelist:
        for attr in ("stress_period_data", "perioddata"):
            d = getattr(p, attr, None)
            if d is None or not hasattr(d, "get_active_key_list"):
                continue
            try:
                data = d.get_data()
            except Exception as e:  # noqa: BLE001
                res.append([p.filename, attr, {"error": str(e)[:100]}])
                continue
            if isinstance(data, dict):
                rows = {str(k): None if v is None else plain(v.tolist()) for k, v in data.items()}
                res.append([p.filename, attr, rows])
    return res


def model_fixture(sim, name, periods=False):
    m = sim.get_model(name)
    nam = {str(r[1]).lower() for r in m.name_file.packages.get_data()}
    pk = [[p.package_name, p.filename, p.package_type] for p in m.packagelist
          if p.filename.lower() in nam]
    res = {"name": name, "type": m.model_type, "packages": pk}
    for key, fn in (("grid", grid_fixture), ("time", time_fixture), ("output", output_fixture)):
        try:
            res[key] = fn(m)
        except Exception as e:  # noqa: BLE001
            res[key] = {"error": f"{type(e).__name__}: {e}"[:200]}
    pouts = []
    for p in m.packagelist:
        o = output_fixture(p)
        if o.get("methods"):
            pouts.append([p.filename, o])
    res["package_outputs"] = pouts
    if periods:
        res["periods"] = period_fixture(m)
    return res


def load_one(sim_dir):
    import flopy

    path = EXAMPLES / sim_dir
    try:
        sim = flopy.mf6.MFSimulation.load(sim_ws=str(path), verbosity_level=0)
    except Exception as e:  # noqa: BLE001
        return sim_dir, {"error": f"{type(e).__name__}: {e}"[:300]}
    res = {
        "models": [model_fixture(sim, n, sim_dir in PERIOD_CASES) for n in sim.model_names],
        "solutions": [p.filename for p in sim._solution_files.values()],
        "exchanges": [p.filename for p in sim._exchange_files.values()],
    }
    return sim_dir, res


def run_order(root):
    dirs = []
    for line in (root / "runall.bat").read_text().splitlines():
        line = line.strip()
        if line.startswith("cd ") and not line[3:].startswith(".."):
            dirs.append(line[3:].strip().replace("\\", "/"))
    return dirs


def main():
    global EXAMPLES
    ap = argparse.ArgumentParser()
    ap.add_argument("--examples", default=str(EXAMPLES))
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--only", default="")
    a = ap.parse_args()
    EXAMPLES = Path(a.examples)
    OUT.mkdir(parents=True, exist_ok=True)
    dirs = [d for d in run_order(EXAMPLES) if a.only in d]
    with Pool(a.jobs, initializer=_init, initargs=(str(EXAMPLES),)) as pool:
        results = dict(pool.map(load_one, dirs))
    (OUT / "examples.json").write_text(json.dumps(results, indent=None, sort_keys=True))
    import fixtures_api_built

    (OUT / "built.json").write_text(json.dumps(fixtures_api_built.build(), indent=1))
    print(f"{len(results)} simulation folders, "
          f"{sum('error' in r for r in results.values())} FloPy load errors")


def _init(examples):
    global EXAMPLES
    EXAMPLES = Path(examples)


if __name__ == "__main__":
    main()
