"""Build the FloPy reference fixtures for flors' zone budgets (ZoneBudget6 with zbud6).

Each case copies one official MODFLOW 6 example (DIS, DISV, DISU) to a temporary folder,
applies the patch files kept with the reader fixtures, runs mf6, then for each zone set
runs FloPy 3.12.0's ``model.output.zonebudget(izone)``: ``write_input``, ``run_model``
with zbud6 and ``get_budget`` with several selections. The zone and name files are kept
as FloPy wrote them; zbud6's CSV and listing files and the budget tables as hashes. The
Rust test crates/flors/tests/zonebudget.rs reads crates/flors/tests/fixtures/zonbud.

Hashes are the word-wise FNV-1a of scripts/fixtures_api.py: floats by their IEEE 754 bits,
text by its bytes.

Usage: python scripts/fixtures_zonbud.py [--mf6 PATH] [--examples DIR]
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
from flopy.utils.zonbud import ZoneFile6

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "crates" / "flors" / "tests" / "fixtures" / "zonbud"
PATCHES = ROOT / "crates" / "flors" / "tests" / "fixtures" / "readers"
MF6_DIR = Path(r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64")
MASK = (1 << 64) - 1

# Zone patterns are formulas of the cell number i, so the Rust test builds the same zones;
# "with0" leaves some cells in zone 0, which zbud6 treats as outside every zone.
PATTERNS = {"mod3": lambda i: i % 3 + 1, "with0": lambda i: (7 * i) % 4}
CASES = {
    "dis": {"example": "ex-gwf-advtidal", "zones": ["mod3", "with0"]},
    "disv": {"example": "ex-gwf-u1disv", "zones": ["mod3", "with0"]},
    "disu": {
        "example": "ex-gwf-rad-disu",
        "patches": ["ex-gwf-rad-disu.obs", "ex-gwf-rad-disu.oc"],
        "zones": ["mod3", "with0"],
    },
}
ALIASES = {"1": "north west", "3": "river"}


def fnv(words):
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
    values = list(values)
    return {"n": len(values), "hash": fnv(fword(v) for v in values)}


def hash_bytes(b):
    return {"n": len(b), "hash": fnv(b)}


def table(rec):
    """A get_budget record array: field names, names and every column hashed."""
    fields = list(rec.dtype.names)
    zones = [
        f for f in fields if f not in ("totim", "time_step", "stress_period", "name")
    ]
    return {
        "fields": fields,
        "n": len(rec),
        "names": hash_bytes("\n".join(rec["name"]).encode()),
        "totim": hash_floats(rec["totim"]),
        "time_step": hash_floats(rec["time_step"]),
        "stress_period": hash_floats(rec["stress_period"]),
        "zones": {z: hash_floats(rec[z]) for z in zones},
    }


def selections(zb, use_aliases):
    """get_budget with no selection, net, two names, and two zones (number and name)."""
    full = zb.get_budget()
    first = full["name"][0]
    bare = "ZONE_1" if "FROM_ZONE_1" in full["name"] else first
    names = [bare, str(full["name"][1])]
    zone_two = "river" if use_aliases else "ZONE_2"
    out = {"all": {"args": {}, "table": table(full)}}
    out["net"] = {"args": {"net": True}, "table": table(zb.get_budget(net=True))}
    out["names"] = {
        "args": {"names": names},
        "table": table(zb.get_budget(names=list(names))),
    }
    zones = [1, zone_two if use_aliases else 2]
    want = zb.get_budget(names=list(names), zones=list(zones), net=True)
    out["names_zones_net"] = {
        "args": {"names": names, "zones": zones, "net": True},
        "table": table(want),
    }
    return out


def run_zone_set(ws, model, pattern, zbud6, use_aliases):
    n = model.modelgrid.nnodes
    izone = np.array([PATTERNS[pattern](i) for i in range(n)]).reshape(
        model.modelgrid.shape
    )
    zb = model.output.zonebudget(izone)
    if use_aliases:
        ZoneFile6(zb, izone, aliases={int(k): v for k, v in ALIASES.items()})
    zb.write_input()
    ok, _ = zb.run_model(exe_name=zbud6, silent=True)
    assert ok, f"zbud6 failed in {ws}"
    out = {
        "pattern": pattern,
        "shape": [int(s) for s in model.modelgrid.shape],
        "aliases": ALIASES if use_aliases else {},
        "zon": (ws / "zonebud.zon").read_bytes().decode(),
        "nam": (ws / "zonebud.zbnam").read_bytes().decode(),
        "csv": hash_bytes((ws / "zonebud.csv").read_bytes()),
        "lst": hash_bytes((ws / "zonebud.lst").read_bytes()),
        "budgets": selections(zb, use_aliases),
    }
    return out


def build(name, case, mf6, zbud6, examples, root):
    ws = root / name
    shutil.copytree(Path(examples) / case["example"], ws)
    for p in case.get("patches", []):
        shutil.copy(PATCHES / p, ws / p)
    res = subprocess.run([mf6], cwd=ws, capture_output=True, text=True, check=False)
    assert "Normal termination" in res.stdout, f"mf6 failed for {name}"
    sim = flopy.mf6.MFSimulation.load(sim_ws=str(ws), verbosity_level=0)
    model = sim.get_model()
    sets = []
    for k, pattern in enumerate(case["zones"]):
        sets.append(run_zone_set(ws, model, pattern, zbud6, use_aliases=k == 1))
    return {
        "example": case["example"],
        "patches": case.get("patches", []),
        "model": model.name,
        "flopy": flopy.__version__,
        "zone_sets": sets,
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument(
        "--mf6", default=os.environ.get("FLORS_MF6", str(MF6_DIR / "bin" / "mf6.exe"))
    )
    ap.add_argument("--examples", default=str(MF6_DIR / "examples"))
    args = ap.parse_args()
    zbud6 = str(Path(args.mf6).with_name("zbud6" + Path(args.mf6).suffix))
    OUT.mkdir(parents=True, exist_ok=True)
    root = Path(tempfile.mkdtemp(prefix="flors_zonbud_fx_"))
    try:
        for name, case in CASES.items():
            fx = build(name, case, args.mf6, zbud6, args.examples, root)
            with open(OUT / f"{name}.json", "w", encoding="utf-8", newline="\n") as f:
                json.dump(fx, f, indent=1)
            print(f"{name}: {len(fx['zone_sets'])} zone sets written")
    finally:
        shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    main()
