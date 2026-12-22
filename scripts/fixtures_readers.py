"""Build the FloPy reference fixtures for the flors output readers.

Each case copies one official MODFLOW 6 example to a temporary folder, applies
the patch files kept next to the fixtures, runs mf6, reads every output file
with FloPy 3.12.0 and writes one JSON file to crates/flors/tests/fixtures/readers.
The Rust test (crates/flors/tests/readers.rs) reads the same JSON, so the list of
cases and files lives in one place.

Large arrays are stored as a word-wise FNV-1a hash over the exact bit patterns
(floats as IEEE 754 bits, NaN made canonical; integers as 64-bit two's
complement), so equal hashes mean every value is bit-identical.

Usage: python scripts/fixtures_readers.py [--mf6 PATH] [--examples DIR]
"""

import argparse
import json
import math
import os
import shutil
import struct
import subprocess
import tempfile
from pathlib import Path

import flopy
import numpy as np
from flopy.mf6.utils import MfGrdFile
from flopy.utils import CellBudgetFile, HeadFile, Mf6ListBudget, Mf6Obs
from flopy.utils.observationfile import CsvFile

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates" / "flors" / "tests" / "fixtures" / "readers"
MF6_DIR = Path(r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64")

CASES = {
    "dis": {
        "example": "ex-gwf-advtidal",
        "heads": [["ex-gwf-advtidal.hds", "head"]],
        "budgets": ["ex-gwf-advtidal.cbc"],
        "grbs": ["ex-gwf-advtidal.dis.grb"],
        "lists": [["ex-gwf-advtidal.lst", "VOLUME BUDGET FOR ENTIRE MODEL"]],
        "obs_csv": ["ex-gwf-advtidal.ghb.obs.csv", "ex-gwf-advtidal.obs.head.csv"],
        "ts_cells": [[0, 0, 0], [2, 14, 9], [1, 7, 4]],
    },
    "disv": {
        "example": "ex-gwf-u1disv",
        "heads": [["ex-gwf-u1disv.hds", "head"]],
        "budgets": ["ex-gwf-u1disv.cbc"],
        "grbs": ["ex-gwf-u1disv.disv.grb"],
        "lists": [["ex-gwf-u1disv.lst", "VOLUME BUDGET FOR ENTIRE MODEL"]],
        "ts_cells": [[0, 0, 0], [0, 0, 60], [0, 0, 120]],
    },
    "disu": {
        "example": "ex-gwf-rad-disu",
        "patches": ["ex-gwf-rad-disu.obs", "ex-gwf-rad-disu.oc"],
        "heads": [["ex-gwf-rad-disu.hds", "head"]],
        "budgets": ["ex-gwf-rad-disu.cbc"],
        "grbs": ["ex-gwf-rad-disu.disu.grb"],
        "lists": [["ex-gwf-rad-disu.lst", "VOLUME BUDGET FOR ENTIRE MODEL"]],
        "obs_csv": ["ex-gwf-rad-disu.obs.head.csv"],
        "obs_bin": ["ex-gwf-rad-disu.obs.head.bin"],
        "budget_csv": ["ex-gwf-rad-disu.bud.csv"],
        "ts_cells": [[0, 0, 0], [0, 0, 12], [0, 0, 549]],
    },
    "gwt": {
        "example": "ex-gwt-mt3dms-p01a",
        "heads": [["gwt-p01-mf6.ucn", "concentration"], ["gwf-p01-mf6.hds", "head"]],
        "budgets": ["gwt-p01-mf6.cbc", "gwf-p01-mf6.cbc"],
        "grbs": ["gwf-p01-mf6.dis.grb"],
        "lists": [
            ["gwt-p01-mf6.lst", "MASS BUDGET FOR ENTIRE MODEL"],
            ["gwf-p01-mf6.lst", "VOLUME BUDGET FOR ENTIRE MODEL"],
        ],
        "ts_cells": [[0, 0, 0], [0, 0, 50], [0, 0, 100]],
    },
    "gwe": {
        "example": "ex-gwe-danckwerts",
        "heads": [
            ["gwe-danckwerts.ucn", "temperature"],
            ["gwe-danckwerts.uze.bin", "temperature"],
            ["gwf-danckwerts.uzfwc.bin", "water-content"],
        ],
        "budgets": [
            "gwe-danckwerts.cbc",
            "gwe-danckwerts.uze.bud",
            "gwf-danckwerts.uzf.bud",
        ],
        "grbs": ["gwf-danckwerts.dis.grb"],
        "lists": [
            ["gwe-danckwerts.lst", "ENERGY BUDGET FOR ENTIRE MODEL"],
            ["gwf-danckwerts.lst", "VOLUME BUDGET FOR ENTIRE MODEL"],
        ],
        "ts_cells": [[0, 0, 0], [50, 0, 0], [100, 0, 0], [0, 0, 50], [0, 0, 99]],
    },
}

MASK = (1 << 64) - 1


def fnv(words):
    """Word-wise FNV-1a over 64-bit words; must match `fnv` in tests/readers.rs."""
    h = 0xCBF29CE484222325
    for w in words:
        h = ((h ^ w) * 0x100000001B3) & MASK
    return f"{h:016x}"


def fword(x):
    x = float(x)
    if math.isnan(x):
        return 0x7FF8000000000000
    return struct.unpack("<Q", struct.pack("<d", x))[0]


def iword(x):
    return int(x) & MASK


def hash_floats(a):
    return fnv(fword(v) for v in np.asarray(a, dtype=np.float64).ravel().tolist())


def hash_ints(a):
    return fnv(iword(v) for v in np.asarray(a).ravel().tolist())


def hash_record(rec):
    """Hash one budget record: an array, or the rows of a list record."""
    if rec.dtype.names is None:
        return hash_floats(rec), int(rec.size), ""
    names = rec.dtype.names
    words = []
    for row in rec.tolist():
        for name, v in zip(names, row):
            words.append(iword(v) if name in ("node", "node2") else fword(v))
    return fnv(words), int(rec.shape[0]), ",".join(names)


def num(x):
    """Plain Python number for JSON (FloPy returns numpy scalars)."""
    if isinstance(x, (np.integer, int)):
        return int(x)
    return float(x)


def fit_cells(cells, nlay, nrow, ncol):
    """Keep the cells that exist in this file's (nlay, nrow, ncol) shape."""
    ok = [c for c in cells if c[0] < nlay and c[1] < nrow and c[2] < ncol]
    return ok or [[0, 0, 0]]


def head_fixture(path, text, cells):
    h = HeadFile(path, text=text)
    cells = fit_cells(cells, h.nlay, h.nrow, h.ncol)
    ra = h.recordarray
    rows = [
        [num(r["kstp"]), num(r["kper"]), num(r["pertim"]), num(r["totim"]),
         r["text"].decode().strip(), num(r["ncol"]), num(r["nrow"]), num(r["ilay"])]
        for r in ra
    ]
    words = []
    for r in ra:
        words += [iword(r["kstp"]), iword(r["kper"]), fword(r["pertim"]), fword(r["totim"]),
                  iword(r["ncol"]), iword(r["nrow"]), iword(r["ilay"])]
    times = [float(t) for t in h.get_times()]
    kk = h.get_kstpkper()
    pick = sorted({0, len(kk) // 2, len(kk) - 1})
    idxs = sorted({0, len(h) // 2, len(h) - 1})
    alldata = h.get_alldata()
    ts = h.get_ts(idx=[tuple(c) for c in cells])
    return {
        "file": Path(path).name, "text": text, "len": len(h),
        "nlay": num(h.nlay), "nrow": num(h.nrow), "ncol": num(h.ncol),
        "times": times, "kstpkper": [[num(a), num(b)] for a, b in kk],
        "header_hash": fnv(words), "headers_head": rows[:3], "headers_tail": rows[-3:],
        "texts": sorted({r[4] for r in rows}),
        "by_time": [hash_floats(h.get_data(totim=t)) for t in times],
        "by_kstpkper": [[list(kk[i]), hash_floats(h.get_data(kstpkper=kk[i]))] for i in pick],
        "by_idx": [[i, hash_floats(h.get_data(idx=i))] for i in idxs],
        "last": hash_floats(h.get_data()),
        "layer": [h.nlay - 1, hash_floats(h.get_data(mflay=h.nlay - 1))],
        "first_values": [float(v) for v in h.get_data(totim=times[0]).ravel()[:5]],
        "alldata_shape": list(alldata.shape), "alldata": hash_floats(alldata),
        "ts_cells": cells, "ts": ts.tolist(),
    }


def budget_fixture(path, cells):
    c = CellBudgetFile(path, precision="double")
    cells = fit_cells(cells, c.nlay, c.nrow, c.ncol)
    ra = c.recordarray
    rows, words = [], []
    for r in ra:
        rows.append([num(r["kstp"]), num(r["kper"]), r["text"].decode().strip(),
                     num(r["ncol"]), num(r["nrow"]), num(r["nlay"]), num(r["imeth"]),
                     num(r["delt"]), num(r["pertim"]), num(r["totim"]),
                     r["modelnam"].decode().strip(), r["paknam"].decode().strip(),
                     r["modelnam2"].decode().strip(), r["paknam2"].decode().strip()])
        words += [iword(r[k]) for k in ("kstp", "kper", "ncol", "nrow", "nlay", "imeth")]
        words += [fword(r[k]) for k in ("delt", "pertim", "totim")]
    records = [list(hash_record(c.get_record(i))) for i in range(len(c))]
    names = [n.strip() for n in c.get_unique_record_names(decode=True)]
    kk = c.get_kstpkper()
    times = [float(t) for t in c.get_times()]
    pak_to = [p.strip() for p in c.get_unique_package_names(decode=True, to=True)]
    queries = []

    def query(args, **kw):
        got = c.get_data(**kw)
        queries.append({"args": args, "hashes": [hash_record(r)[0] for r in got]})

    for name in names:
        query({"text": name, "kstpkper": kk[0]}, text=name, kstpkper=kk[0])
        query({"text": name, "kstpkper": kk[-1]}, text=name, kstpkper=kk[-1])
    query({"totim": times[-1]}, totim=times[-1])
    query({"idx": len(c) - 1}, idx=len(c) - 1)
    query({"text": names[-1].lower()[:3]}, text=names[-1].lower()[:3])
    for p in pak_to:
        if p:
            query({"paknam2": p}, paknam2=p)
    full3d = []
    for name in names:
        ids = c.get_indices(name)
        i = int(ids[-1])
        rec = c.get_record(i)
        variables = ["q"] + [v for v in (rec.dtype.names or [])[3:]]
        for v in variables[:2]:
            arr = c.get_record(i, full3D=True, variable=v)
            filled = np.ma.filled(np.ma.asarray(arr).astype(np.float64), np.nan)
            full3d.append({"idx": i, "variable": v, "shape": list(filled.shape),
                           "hash": hash_floats(filled)})
    ts = []
    for name in names:
        if name == "FLOW-JA-FACE":
            continue
        vals = c.get_ts(idx=[tuple(x) for x in cells], text=name)
        ts.append({"text": name, "values": np.asarray(vals).tolist()})
    return {
        "file": Path(path).name, "len": len(c),
        "nlay": num(c.nlay), "nrow": num(c.nrow), "ncol": num(c.ncol),
        "times": times, "kstpkper": [[num(a), num(b)] for a, b in kk],
        "names": names,
        "paknam": [p.strip() for p in c.get_unique_package_names(decode=True)],
        "paknam2": pak_to,
        "header_hash": fnv(words), "headers_head": rows[:3], "headers_tail": rows[-3:],
        "records": records,
        "indices": {n: [int(i) for i in c.get_indices(n)] for n in names},
        "queries": queries, "full3d": full3d, "ts_cells": cells, "ts": ts,
    }


def grb_fixture(path):
    g = MfGrdFile(str(path))
    keys, values = [], {}
    for key in g._recordkeys:
        dt, nd, shp = g._recorddict[key]
        tname = {np.int32: "INTEGER", np.float64: "DOUBLE", np.float32: "SINGLE",
                 str: "CHARACTER"}[dt]
        keys.append([key, tname, nd, list(shp)])
        v = g._datadict[key]
        if dt is str:
            values[key] = v
        elif nd == 0:
            values[key] = num(v)
        else:
            arr = np.asarray(v)
            h = hash_ints(arr) if dt is np.int32 else hash_floats(arr)
            values[key] = {"len": int(arr.size), "hash": h,
                           "first": [num(x) for x in arr.ravel()[:3]]}
    out = {
        "file": Path(path).name, "grid_type": g.grid_type, "version": num(g.version),
        "keys": keys, "values": values, "nodes": num(g.nodes), "nja": num(g.nja),
        "shape": [num(s) for s in g.shape], "ia": hash_ints(g.ia), "ja": hash_ints(g.ja),
        "crs": g.crs,
    }
    if g.iavert is not None:
        out["iavert"] = hash_ints(g.iavert)
        out["javert"] = hash_ints(g.javert)
        iverts = g.iverts
        out["iverts"] = hash_ints([len(c) for c in iverts] + [v for c in iverts for v in c])
    if g.verts is not None:
        # FloPy gives DISU vertices as [number, x, y] rows and DISV ones as [x, y] rows.
        xy = np.asarray(g.verts, dtype=np.float64)
        out["verts"] = hash_floats(xy[:, -2:])
    if g.cellcenters is not None:
        out["cellcenters"] = hash_floats(g.cellcenters)
    return out


def list_fixture(path, key):
    lb = Mf6ListBudget(str(path), budgetkey=key)
    out = {"file": Path(path).name, "key": key, "valid": lb.isvalid()}
    if not lb.isvalid():
        return out
    inc, cum = lb.get_budget()
    out["names"] = list(inc.dtype.names)
    out["inc"] = [[num(x) for x in row] for row in inc.tolist()]
    # FloPy never fills the tslen column of its cumulative array (np.recarray leaves it
    # uninitialised), so it holds memory garbage and is left out.
    out["cum"] = [[num(x) for x in row[:-1]] for row in cum.tolist()]
    out["times"] = [num(t) for t in lb.get_times()]
    out["kstpkper"] = [[num(a), num(b)] for a, b in lb.get_kstpkper()]
    return out


def obs_fixture(path, binary):
    o = Mf6Obs(str(path), isBinary=binary)
    return {
        "file": Path(path).name, "binary": binary, "names": o.get_obsnames(),
        "nobs": num(o.get_nobs()), "ntimes": num(o.get_ntimes()),
        "times": [num(t) for t in o.get_times()],
        "data": [[num(x) for x in row] for row in o.get_data().tolist()],
    }


def csv_fixture(path):
    c = CsvFile(str(path))
    return {
        "file": Path(path).name, "columns": list(c.data.dtype.names), "names": c.obsnames,
        "data": [[num(x) for x in row] for row in c.data.tolist()],
    }


def run_case(name, case, mf6, examples):
    ws = Path(tempfile.mkdtemp(prefix=f"flors_fix_{name}_"))
    shutil.copytree(examples / case["example"], ws, dirs_exist_ok=True)
    for p in case.get("patches", []):
        shutil.copy(OUT / p, ws / p)
    res = subprocess.run([mf6], cwd=ws, capture_output=True, text=True)
    if "Normal termination" not in res.stdout:
        raise RuntimeError(f"mf6 failed for {name} in {ws}")
    cells = case["ts_cells"]
    fix = {
        "flopy": flopy.__version__, "case": name, "example": case["example"],
        "patches": case.get("patches", []),
        "heads": [head_fixture(ws / f, t, cells) for f, t in case["heads"]],
        "budgets": [budget_fixture(ws / f, cells) for f in case["budgets"]],
        "grbs": [grb_fixture(ws / f) for f in case["grbs"]],
        "lists": [list_fixture(ws / f, k) for f, k in case["lists"]],
        "obs": [obs_fixture(ws / f, False) for f in case.get("obs_csv", [])]
        + [obs_fixture(ws / f, True) for f in case.get("obs_bin", [])],
        "csv": [csv_fixture(ws / f) for f in case.get("budget_csv", [])],
    }
    shutil.rmtree(ws, ignore_errors=True)
    return fix


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--mf6", default=os.environ.get("FLORS_MF6",
                                                    str(MF6_DIR / "bin" / "mf6.exe")))
    ap.add_argument("--examples", default=str(MF6_DIR / "examples"))
    ap.add_argument("cases", nargs="*", default=list(CASES))
    a = ap.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    for name in a.cases:
        fix = run_case(name, CASES[name], a.mf6, Path(a.examples))
        dest = OUT / f"{name}.json"
        text = json.dumps(fix, separators=(",", ":"), default=num) + "\n"
        dest.write_text(text, encoding="ascii", newline="\n")
        print(f"{name}: {dest.stat().st_size} bytes")


if __name__ == "__main__":
    main()
