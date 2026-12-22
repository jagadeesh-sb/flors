"""Combine FloPy's and flors' timings into the numbers behind the speed charts.

    python bench/scripts/summarize.py

Reads bench/results/flopy_times.json (scripts/golden.py) and
bench/results/flors_times.json (cargo test --test golden with FLORS_BENCH_OUT),
keeps the examples both timed, and writes bench/results/summary.json: per step
(load, write, read, load+write) the total seconds, the median per example and
the median of the per-example FloPy/flors ratios. Prints the same as a table.
"""

from __future__ import annotations

import json
import statistics
import sys
from pathlib import Path

RESULTS = Path(__file__).resolve().parents[1] / "results"
STEPS = ["load_s", "write_s", "read_s", "mf6_s"]


def main() -> int:
    fp = json.loads((RESULTS / "flopy_times.json").read_text())
    fl = json.loads((RESULTS / "flors_times.json").read_text())
    both = sorted(
        e
        for e, t in fp["examples"].items()
        if t.get("status") == "ok" and e in fl["examples"]
    )
    out = {
        "examples": len(both),
        "flopy_date": fp["date"],
        "flors_date": fl["date"],
        "flopy_cold_import_median_s": fp["cold_import_median_s"],
        "steps": {},
    }
    rows = {}
    for step in STEPS + ["load_write_s"]:

        def get(doc, e, step=step):
            t = doc["examples"][e]
            return t["load_s"] + t["write_s"] if step == "load_write_s" else t[step]

        a = [get(fp, e) for e in both]
        b = [get(fl, e) for e in both]
        ratios = [x / y for x, y in zip(a, b) if y > 0]
        rows[step] = {
            "flopy_total_s": sum(a),
            "flors_total_s": sum(b),
            "flopy_median_s": statistics.median(a),
            "flors_median_s": statistics.median(b),
            "median_ratio": statistics.median(ratios) if ratios else None,
            "min_ratio": min(ratios) if ratios else None,
            "max_ratio": max(ratios) if ratios else None,
        }
    out["steps"] = rows
    out["per_example"] = {
        e: {"flopy": fp["examples"][e], "flors": fl["examples"][e]} for e in both
    }
    (RESULTS / "summary.json").write_text(json.dumps(out, indent=1))
    print(f"{len(both)} examples timed by both")
    print(
        f"{'step':<14}{'FloPy total':>13}{'flors total':>13}{'median ratio':>14}"
        f"{'min':>9}{'max':>11}"
    )
    for step, r in rows.items():
        ratio = r["median_ratio"]
        print(
            f"{step:<14}{r['flopy_total_s']:>12.1f}s{r['flors_total_s']:>12.2f}s"
            f"{ratio if ratio is not None else float('nan'):>14.1f}"
            f"{r['min_ratio'] or float('nan'):>9.1f}{r['max_ratio'] or float('nan'):>11.1f}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
