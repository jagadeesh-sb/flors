"""Run every MODFLOW 6 example through FloPy 3.12.0 and save compact references.

    python scripts/golden.py [--only NAME] [--jobs 4]

For each of the examples that ship with MODFLOW 6 (runall.bat order), in a fresh
process: FloPy MFSimulation.load, write with write_headers=False to a new
folder, run MODFLOW 6, and read every output file with FloPy's readers. The
untouched example runs at the same time, unless its outputs are already in the
golden cache (see golden_cache.py), so FloPy's outputs can be compared with it.

Writes:
- crates/flors/tests/golden/<example>.json: per output file its byte hash, and
  per series (golden_summary.py) the shape, word hash, min/max/sum, full values
  when small, the original run's hash and FloPy's difference from it;
- bench/results/flopy_times.json: per example FloPy import (cold), load, write,
  MODFLOW 6 and output-read seconds;
- bench/results/flopy_failures.json: examples FloPy cannot load, write or run.

Needs FLORS_MF6 or --mf6. At most --jobs MODFLOW 6 processes run at a time.
"""

from __future__ import annotations

import argparse
import json
import multiprocessing as mp
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REFS = ROOT / "crates" / "flors" / "tests" / "golden"
RESULTS = ROOT / "bench" / "results"
EXAMPLES = Path(
    r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64\examples"
)
LIMIT_MB = 20


def run_order(root: Path) -> list[tuple[str, list[str]]]:
    """Simulation folders in runall.bat order, grouped by example: later simulations of
    an example read the outputs of earlier ones. Same rule as tests/examples.rs."""
    out: list[tuple[str, list[str]]] = []
    for line in (root / "runall.bat").read_text().splitlines():
        line = line.strip()
        if not line.startswith("cd ") or line[3:].startswith(".."):
            continue
        d = line[3:].strip().replace("\\", "/")
        ex = d.split("/")[0]
        if out and out[-1][0] == ex:
            out[-1][1].append(d)
        else:
            out.append((ex, [d]))
    return out


def cold_import(n: int = 5) -> list[float]:
    """Seconds to import FloPy in `n` fresh Python processes."""
    code = "import time;t=time.perf_counter();import flopy;print(time.perf_counter()-t)"
    return [
        float(subprocess.check_output([sys.executable, "-c", code], text=True))
        for _ in range(n)
    ]


def versions(mf6: str) -> dict:
    """Versions that produced the references."""
    import flopy
    import numpy

    out = subprocess.run(
        [mf6, "-v"], capture_output=True, text=True, check=False
    ).stdout.strip()
    return {
        "flopy": flopy.__version__,
        "numpy": numpy.__version__,
        "python": platform.python_version(),
        "mf6": out.splitlines()[-1] if out else "",
    }


def task(t: dict) -> dict:
    """Pool entry point: golden_one.run in this fresh worker process."""
    sys.path.insert(0, str(Path(__file__).parent))
    import golden_one

    try:
        return golden_one.run(t)
    except Exception as e:  # noqa: BLE001 - one bad example must not stop the rest
        return {"example": t["example"], "crash": golden_one._error(e)}


def merge(path: Path, new: dict, key: str) -> dict:
    """Merge per-example results into an existing results file (for --only runs)."""
    old = json.loads(path.read_text()) if path.is_file() else {}
    old.setdefault(key, {}).update(new[key])
    old.update({k: v for k, v in new.items() if k != key})
    return old


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--mf6", default=os.environ.get("FLORS_MF6"))
    ap.add_argument(
        "--examples",
        type=Path,
        default=Path(os.environ.get("FLORS_EXAMPLES", EXAMPLES)),
    )
    ap.add_argument("--only", help="run examples whose name contains this")
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args()
    if not a.mf6:
        sys.exit("set FLORS_MF6 or pass --mf6")
    sys.path.insert(0, str(Path(__file__).parent))
    import golden_fnv

    golden_fnv.self_check()
    if not golden_fnv.HAVE_NUMBA:
        print("numba not found: hashing in pure Python is very slow", file=sys.stderr)
    order = run_order(a.examples)
    if a.only:
        order = [o for o in order if a.only in o[0]]
    vers = versions(a.mf6)
    work = Path(tempfile.gettempdir()) / "flors_golden_py"
    REFS.mkdir(parents=True, exist_ok=True)
    RESULTS.mkdir(parents=True, exist_ok=True)
    started = time.perf_counter()
    with mp.Manager() as mgr:
        slots = mgr.BoundedSemaphore(a.jobs)
        tasks = [
            {
                "example": ex,
                "sims": sims,
                "mf6": a.mf6,
                "slots": slots,
                "examples": str(a.examples),
                "work": str(work),
                "versions": vers,
            }
            for ex, sims in order
        ]
        results = {}
        with mp.get_context("spawn").Pool(a.jobs, maxtasksperchild=1) as pool:
            for r in pool.imap_unordered(task, tasks):
                results[r["example"]] = r
                if "ref" in r:
                    text = json.dumps(r["ref"], separators=(",", ":"))
                    (REFS / f"{r['example']}.json").write_text(text)
                print(
                    f"[{len(results)}/{len(tasks)}] {r['example']}: "
                    f"{r.get('crash') or r['times']['status']}",
                    flush=True,
                )
    shutil.rmtree(work, ignore_errors=True)
    report(results, vers, a, time.perf_counter() - started)
    return 0


def report(results: dict, vers: dict, a, wall: float) -> None:
    """Write references, timings and failures, and print the counts."""
    times, fails = {}, {}
    for ex, r in sorted(results.items()):
        if "crash" in r:
            fails[ex] = {"stage": "script", "error": r["crash"]}
            continue
        times[ex] = r["times"]
        f = r["ref"]["flopy"]
        if f["status"] != "ok":
            fails[ex] = {"stage": f["status"], "error": f["error"]}
    imports = cold_import()
    head = {
        "date": datetime.now().astimezone().date().isoformat(),
        "machine": platform.processor(),
        "cpus": os.cpu_count(),
        "jobs": a.jobs,
        "versions": vers,
        "cold_import_s": imports,
        "cold_import_median_s": statistics.median(imports),
        "wall_s": wall,
    }
    tfile, ffile = RESULTS / "flopy_times.json", RESULTS / "flopy_failures.json"
    tdoc = dict(head, examples=times)
    fdoc = dict(head, failures=fails)
    if a.only:
        tdoc, fdoc = merge(tfile, tdoc, "examples"), merge(ffile, fdoc, "failures")
        for ex in results:
            if ex not in fails:
                fdoc["failures"].pop(ex, None)
    tfile.write_text(json.dumps(tdoc, indent=1, sort_keys=True))
    ffile.write_text(json.dumps(fdoc, indent=1, sort_keys=True))
    counts(results)
    size = sum(p.stat().st_size for p in REFS.glob("*.json")) / 1e6
    print(f"references: {size:.1f} MB in {REFS}")
    if size > LIMIT_MB:
        print(f"WARNING: references exceed {LIMIT_MB} MB", file=sys.stderr)


def counts(results: dict) -> None:
    """Print how many examples FloPy loads, writes and runs, and how many equal the
    original run in every output byte."""
    refs = [r["ref"] for r in results.values() if "ref" in r]
    st = [r["flopy"]["status"] for r in refs]
    loaded = sum(s not in ("load_failed",) for s in st)
    written = sum(s not in ("load_failed", "write_failed") for s in st)
    ran = sum(s == "ok" for s in st)
    same = 0
    for r in refs:
        fs = r["files"].values()
        if (
            r["flopy"]["status"] == "ok"
            and r["original"]["status"] == "ok"
            and fs
            and not r["only_in_original"]
            and all(f.get("original_bytes_fnv") == f["bytes_fnv"] for f in fs)
        ):
            same += 1
    n = len(results)
    print(
        f"FloPy loads {loaded} of {n}, writes {written}, runs {ran}; "
        f"{same} examples give output identical to the original run in every byte"
    )


if __name__ == "__main__":
    sys.exit(main())
