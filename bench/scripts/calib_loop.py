"""Calibration-loop benchmark: change one parameter, write, run MODFLOW 6, read heads, N times.

    python bench/scripts/calib_loop.py --out bench/results/runs/<run>/calib.json [--n 50]

One small official example (ex-gwf-twri01 by default) is loaded once; then each
iteration scales K of layer 1 by a factor from 0.5 to just under 1.5 (rounded to the
9 significant digits FloPy writes, so all engines run the same input), writes the
whole simulation, runs MODFLOW 6 and reads the heads of the last time. Four ways:

- flopy:    a Python script with FloPy 3.12.0;
- flors-py: the same script with ``import flors as flopy``;
- flors-rs: the same loop in Rust (bench/calib-rs, built with cargo --release);
- mf6:      MODFLOW 6 alone, N runs of the input flors-rs wrote, as the floor.

Each runs in a fresh process; `process_s` is that process's wall time from start to
exit, Python start and imports included. Needs FLORS_MF6 or --mf6.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EXAMPLES = Path(
    r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64\examples"
)
RUST_BIN = ROOT / "target" / "release" / "flors-calib.exe"
ENGINES = ("flopy", "flors-py", "flors-rs", "mf6")


def factor(i: int, n: int) -> float:
    """The same factor as bench/calib-rs: 0.5 to just under 1.5 in equal steps."""
    return 0.5 + i / n


def nine_digits(x: float) -> float:
    """`x` rounded to 9 significant digits, as FloPy writes it, so every engine hands
    MODFLOW 6 the same number."""
    return float(f"{x:.8e}")


def worker(
    engine: str, src: str, work: str, mf6: str, n: int, heads: str, keep: str
) -> dict:
    """The Python loop; `engine` picks the package. Same code for both packages. The
    heads of every iteration go to `keep` as raw float64 bytes."""
    t0 = time.perf_counter()
    if engine == "flopy":
        import flopy
    else:
        import flors as flopy
    import warnings

    warnings.simplefilter("ignore")
    out = {"engine": engine, "import_s": time.perf_counter() - t0}
    t0 = time.perf_counter()
    sim = flopy.mf6.MFSimulation.load(sim_ws=src, exe_name=mf6, verbosity_level=0)
    out["load_s"] = time.perf_counter() - t0
    sim.set_sim_path(work)
    gwf = sim.get_model()
    k0 = gwf.npf.k.array.copy()
    steps = {s: [] for s in ("edit_s", "write_s", "run_s", "read_s")}
    kept = []
    for i in range(n):
        t = time.perf_counter()
        k = k0.copy()
        f = factor(i, n)
        k[0] = [[nine_digits(v * f) for v in row] for row in k0[0]]
        gwf.npf.k.set_data(k)
        steps["edit_s"].append(time.perf_counter() - t)
        t = time.perf_counter()
        sim.write_simulation(silent=True)
        steps["write_s"].append(time.perf_counter() - t)
        t = time.perf_counter()
        ok, _ = sim.run_simulation(silent=True)
        if not ok:
            raise SystemExit(f"MODFLOW 6 did not end normally in iteration {i}")
        steps["run_s"].append(time.perf_counter() - t)
        t = time.perf_counter()
        h = flopy.utils.HeadFile(os.path.join(work, heads)).get_data()
        steps["read_s"].append(time.perf_counter() - t)
        kept.append(h.astype("<f8").tobytes())
    Path(keep).write_bytes(b"".join(kept))
    out.update(steps)
    return out


def same_heads(ours: Path, theirs: Path, n: int) -> dict:
    """How many iterations give the same heads bit for bit, and the largest difference."""
    import numpy as np

    x = np.frombuffer(ours.read_bytes(), "<f8").reshape(n, -1)
    y = np.frombuffer(theirs.read_bytes(), "<f8").reshape(n, -1)
    same = sum(bool((a.view("<u8") == b.view("<u8")).all()) for a, b in zip(x, y))
    return {
        "iterations_identical": same,
        "cells": x.shape[1],
        "largest_difference": float(np.abs(x - y).max()),
    }


def mf6_only(mf6: str, ws: Path, n: int) -> dict:
    """MODFLOW 6 alone, `n` runs in `ws`, each timed."""
    runs = []
    for _ in range(n):
        t = time.perf_counter()
        res = subprocess.run([mf6], cwd=ws, capture_output=True, text=True, check=False)
        runs.append(time.perf_counter() - t)
        if "Normal termination" not in res.stdout:
            raise SystemExit(f"mf6 failed in {ws}")
    return {"engine": "mf6", "import_s": 0.0, "load_s": 0.0, "run_s": runs}


def launch(engine: str, a, work: Path, keep: Path) -> dict:
    """Run one engine in a fresh process; its own JSON plus the process wall time."""
    src = str(a.examples / a.example)
    if engine == "flors-rs":
        cmd = [str(a.rust_bin), src, str(work), a.mf6, str(a.n), a.heads, str(keep)]
    else:
        cmd = [sys.executable, __file__, "--worker", engine, "--work", str(work)]
        cmd += ["--mf6", a.mf6, "--n", str(a.n), "--example", a.example]
        cmd += ["--heads", a.heads, "--examples", str(a.examples), "--keep", str(keep)]
    t = time.perf_counter()
    res = subprocess.run(cmd, capture_output=True, text=True, check=False)
    wall = time.perf_counter() - t
    if res.returncode != 0:
        raise SystemExit(f"{engine} failed:\n{res.stderr[-2000:]}")
    out = json.loads(res.stdout.strip().splitlines()[-1])
    out["process_s"] = wall
    return out


def summary(r: dict, n: int) -> dict:
    """Totals of one engine's run."""
    run = sum(r["run_s"])
    s = {"process_s": r["process_s"], "per_iteration_s": r["process_s"] / n}
    s["run_total_s"] = run
    s["run_share"] = run / r["process_s"]
    for k in ("import_s", "load_s"):
        s[k] = r[k]
    for k in ("edit_s", "write_s", "read_s"):
        s[k.replace("_s", "_total_s")] = sum(r.get(k, []))
    return s


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--mf6", default=os.environ.get("FLORS_MF6"))
    ap.add_argument(
        "--examples",
        type=Path,
        default=Path(os.environ.get("FLORS_EXAMPLES", EXAMPLES)),
    )
    ap.add_argument("--example", default="ex-gwf-twri01")
    ap.add_argument("--heads", default="ex-gwf-twri01.hds")
    ap.add_argument("--n", type=int, default=50)
    ap.add_argument("--rust-bin", type=Path, default=RUST_BIN)
    ap.add_argument("--out", type=Path)
    ap.add_argument("--worker", choices=("flopy", "flors-py"), help=argparse.SUPPRESS)
    ap.add_argument("--work", help=argparse.SUPPRESS)
    ap.add_argument("--keep", help=argparse.SUPPRESS)
    a = ap.parse_args()
    if not a.mf6:
        sys.exit("set FLORS_MF6 or pass --mf6")
    if a.worker:
        src = str(a.examples / a.example)
        print(json.dumps(worker(a.worker, src, a.work, a.mf6, a.n, a.heads, a.keep)))
        return 0
    if not a.out:
        sys.exit("pass --out")
    base = Path(tempfile.mkdtemp(prefix="flors_calib_"))
    runs = {}
    try:
        for engine in ENGINES:
            work = base / engine
            if engine == "mf6":
                t = time.perf_counter()
                r = mf6_only(a.mf6, base / "flors-rs", a.n)
                r["process_s"] = time.perf_counter() - t
            else:
                r = launch(engine, a, work, base / f"{engine}.heads")
            runs[engine] = r
            print(f"{engine:<9} {r['process_s']:7.2f} s for {a.n} iterations")
        agree = {
            e: same_heads(base / "flopy.heads", base / f"{e}.heads", a.n)
            for e in ENGINES[1:3]
        }
    finally:
        shutil.rmtree(base, ignore_errors=True)
    doc = {
        "date": datetime.now().astimezone().date().isoformat(),
        "example": a.example,
        "iterations": a.n,
        "summary": {e: summary(r, a.n) for e, r in runs.items()},
        "heads_against_flopy": agree,
        "runs": runs,
    }
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text(json.dumps(doc, indent=1))
    print(json.dumps(agree))
    return 0


if __name__ == "__main__":
    sys.exit(main())
