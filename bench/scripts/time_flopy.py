"""Time FloPy 3.12.0 on every official MODFLOW 6 example: import, load, write, run, read.

    python bench/scripts/time_flopy.py --out bench/results/runs/<run>/flopy.json [--jobs 4]

The same steps and the same code as scripts/golden.py (golden_one.flopy_write,
golden_cache.run_chain, golden_summary.summarize), but nothing is written to the
references or the golden cache, so other runs that read them are not disturbed.
Each example runs in a fresh process, so `import_s` is a cold import of FloPy.
Two changes from golden.py: the original input is not run (it is cached), and the
hash code is loaded before the read timer starts, so `read_s` holds only reading
and hashing. Needs FLORS_MF6 or --mf6.
"""

from __future__ import annotations

import argparse
import contextlib
import json
import multiprocessing as mp
import os
import shutil
import sys
import tempfile
import time
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "scripts"
EXAMPLES = Path(
    r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64\examples"
)


def one(task: dict) -> dict:
    """One example in this fresh worker process."""
    t0 = time.perf_counter()
    import flopy  # noqa: F401 - timed cold import

    times = {"import_s": time.perf_counter() - t0}
    sys.path.insert(0, str(SCRIPTS))
    import golden_cache as cache
    import golden_fnv as fnv
    import golden_one
    import golden_summary
    import numpy as np

    fnv.fold(fnv.BASIS, np.zeros(1, dtype=np.uint64))  # load the compiled hash now
    ex, sims = task["example"], task["sims"]
    work = Path(task["work"]) / ex
    shutil.rmtree(work, ignore_errors=True)
    times.update(load_s=0.0, write_s=0.0, mf6_s=0.0, read_s=0.0, files=0)
    try:
        fp = work / "flopy"
        status, error = golden_one.flopy_write(Path(task["examples"]), fp, sims, times)
        written = golden_one._files(fp) if status == "ok" else set()
        if status == "ok":
            meta = cache.run_chain(task["mf6"], fp, sims, contextlib.nullcontext())
            times["mf6_s"] = sum(meta["mf6_s"].values())
            status, error = meta["status"], meta.get("error", "")
        if status == "ok":
            outs = cache.outputs(fp, written)
            t0 = time.perf_counter()
            for rel in outs:
                golden_summary.summarize(fp / rel)
            times["read_s"] = time.perf_counter() - t0
            times["files"] = len(outs)
    except Exception as e:  # noqa: BLE001 - one bad example must not stop the rest
        status, error = "crash", golden_one._error(e)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    times["status"] = status
    if error:
        times["error"] = error
    return {"example": ex, "times": times}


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
    ap.add_argument("--out", type=Path, required=True)
    a = ap.parse_args()
    if not a.mf6:
        sys.exit("set FLORS_MF6 or pass --mf6")
    sys.path.insert(0, str(SCRIPTS))
    import golden

    order = golden.run_order(a.examples)
    if a.only:
        order = [o for o in order if a.only in o[0]]
    work = Path(tempfile.gettempdir()) / "flors_bench_flopy"
    tasks = [
        {
            "example": ex,
            "sims": sims,
            "mf6": a.mf6,
            "examples": str(a.examples),
            "work": str(work),
        }
        for ex, sims in order
    ]
    started = time.perf_counter()
    results = {}
    with mp.get_context("spawn").Pool(a.jobs, maxtasksperchild=1) as pool:
        for r in pool.imap_unordered(one, tasks):
            results[r["example"]] = r["times"]
            print(
                f"[{len(results)}/{len(tasks)}] {r['example']}: {r['times']['status']}"
            )
    shutil.rmtree(work, ignore_errors=True)
    doc = {
        "date": datetime.now().astimezone().date().isoformat(),
        "engine": "flopy",
        "versions": golden.versions(a.mf6),
        "jobs": a.jobs,
        "wall_s": time.perf_counter() - started,
        "examples": dict(sorted(results.items())),
    }
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text(json.dumps(doc, indent=1))
    ok = sum(t["status"] == "ok" for t in results.values())
    print(f"FloPy: {ok} of {len(results)} examples ok; wall {doc['wall_s']:.0f} s")
    return 0


if __name__ == "__main__":
    sys.exit(main())
