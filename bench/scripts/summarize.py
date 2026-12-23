"""Combine the timed repeats in bench/results/runs/ into bench/results/summary.json.

    python bench/scripts/summarize.py

Each folder under runs/ is one repeat made by repeat.py. Per repeat, every step is
summed over the examples both FloPy and flors finished; across repeats the min and
the median of those sums are kept. Steps:

- load, write, read (open every output file, decode every record, hash the values);
- mf6: the MODFLOW 6 runs, the same program on both sides;
- load_write, and cycle = load + write + mf6 + read.

Cold imports pool the fresh starts of all repeats. The calibration loop keeps each
engine's min and median over the repeats. The counts the Rust golden test printed
in each repeat (golden.log) are copied as they are.
"""

from __future__ import annotations

import json
import statistics
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
RESULTS = HERE.parent / "results"
sys.path.insert(0, str(HERE))
import machine

RUNS = RESULTS / "runs"
STEPS = ("load_s", "write_s", "read_s", "mf6_s")
COUNT_LINES = (
    "flors equals the original run bit for bit",
    "flors equals FloPy bit for bit",
    "FloPy loads, writes and runs",
    "input parity in",
    "largest difference",
)


def step_value(t: dict, step: str) -> float:
    """One example's seconds for a step, sums included."""
    if step == "load_write_s":
        return t["load_s"] + t["write_s"]
    if step == "cycle_s":
        return sum(t[s] for s in STEPS)
    return t[step]


def spread(values: list[float]) -> dict:
    return {"min": min(values), "median": statistics.median(values), "max": max(values)}


def load_run(d: Path) -> dict | None:
    """The files of one repeat, or None while it is not complete."""
    names = ("flopy.json", "flors.json", "import.json", "calib.json", "meta.json")
    if not all((d / n).is_file() for n in names):
        return None
    run = {n.split(".")[0]: json.loads((d / n).read_text()) for n in names}
    log = (d / "golden.log").read_text(encoding="utf-8", errors="replace")
    run["counts"] = [
        ln.strip() for ln in log.splitlines() if ln.strip().startswith(COUNT_LINES)
    ]
    run["passed"] = "test result: ok. 1 passed" in log
    return run


def timings(runs: dict) -> tuple[dict, dict, list[str]]:
    """Per step and engine the sum over examples in each repeat, its spread across
    repeats, and the examples used; plus every example's min over repeats."""
    common = None
    for r in runs.values():
        fp, fl = r["flopy"]["examples"], r["flors"]["examples"]
        ok = {e for e, t in fp.items() if t["status"] == "ok" and e in fl}
        common = ok if common is None else common & ok
    both = sorted(common or [])
    steps = {}
    for step in (*STEPS, "load_write_s", "cycle_s"):
        row = {}
        for eng in ("flopy", "flors"):
            sums = [
                sum(step_value(r[eng]["examples"][e], step) for e in both)
                for r in runs.values()
            ]
            row[eng] = dict(spread(sums), per_repeat=sums)
        row["times_faster_min"] = row["flopy"]["min"] / row["flors"]["min"]
        row["times_faster_median"] = row["flopy"]["median"] / row["flors"]["median"]
        ratios = [
            min(step_value(r["flopy"]["examples"][e], step) for r in runs.values())
            / min(step_value(r["flors"]["examples"][e], step) for r in runs.values())
            for e in both
        ]
        row["per_example_ratio"] = spread(ratios)
        steps[step] = row
    per_example = {
        e: {
            eng: {
                s: min(step_value(r[eng]["examples"][e], s) for r in runs.values())
                for s in (*STEPS, "load_write_s")
            }
            for eng in ("flopy", "flors")
        }
        for e in both
    }
    return steps, per_example, both


def imports(runs: dict) -> dict:
    """Cold import seconds, every fresh start of every repeat pooled."""
    out = {}
    for m in ("numpy", "flors", "flopy"):
        inside = [
            v
            for r in runs.values()
            for v in r["import"]["modules"][m]["import_s"]["values"]
        ]
        proc = [
            v
            for r in runs.values()
            for v in r["import"]["modules"][m]["process_s"]["values"]
        ]
        out[m] = {
            "starts": len(inside),
            "import_s": spread(inside),
            "process_s": spread(proc),
        }
    return out


def calibration(runs: dict) -> dict:
    """The calibration loop: each engine's spread over the repeats."""
    first = next(iter(runs.values()))["calib"]
    out = {
        "example": first["example"],
        "iterations": first["iterations"],
        "engines": {},
    }
    for eng in first["summary"]:
        keys = first["summary"][eng]
        out["engines"][eng] = {
            k: spread([r["calib"]["summary"][eng][k] for r in runs.values()])
            for k in keys
        }
    # The fastest repeat of each engine, whole, so its parts add up to its total.
    out["fastest"] = {}
    for eng in first["summary"]:
        name = min(runs, key=lambda n: runs[n]["calib"]["summary"][eng]["process_s"])
        out["fastest"][eng] = dict(runs[name]["calib"]["summary"][eng], repeat=name)
    out["heads_against_flopy"] = {
        n: r["calib"]["heads_against_flopy"] for n, r in runs.items()
    }
    return out


def main() -> int:
    runs = {}
    for d in sorted(p for p in RUNS.iterdir() if p.is_dir()):
        r = load_run(d)
        if r is None:
            print(f"{d.name}: not complete, left out")
        else:
            runs[d.name] = r
    if not runs:
        sys.exit("no complete repeat in bench/results/runs")
    steps, per_example, both = timings(runs)
    out = {
        "repeats": list(runs),
        "dates": {
            n: [r["meta"]["started"], r["meta"]["finished"]] for n, r in runs.items()
        },
        # Described now: every repeat ran on this machine (meta.json has each record).
        "machine": machine.machine(),
        "versions": next(iter(runs.values()))["flopy"]["versions"],
        "jobs": {
            "flopy": runs[next(iter(runs))]["flopy"]["jobs"],
            "flors": runs[next(iter(runs))]["flors"]["jobs"],
        },
        "examples": len(both),
        "steps": steps,
        "imports": imports(runs),
        "calibration": calibration(runs),
        "golden_counts": {n: r["counts"] for n, r in runs.items()},
        "golden_passed": {n: r["passed"] for n, r in runs.items()},
        "machine_before": {n: r["meta"]["wait"] for n, r in runs.items()},
        "per_example": per_example,
    }
    (RESULTS / "summary.json").write_text(json.dumps(out, indent=1))
    print(f"{len(runs)} repeats, {len(both)} examples timed by both in every repeat")
    print(f"{'step':<14}{'FloPy min':>11}{'flors min':>11}{'faster':>8}{'median':>8}")
    for s, r in steps.items():
        print(
            f"{s:<14}{r['flopy']['min']:>10.1f}s{r['flors']['min']:>10.2f}s"
            f"{r['times_faster_min']:>7.1f}x{r['times_faster_median']:>7.1f}x"
        )
    for m, v in out["imports"].items():
        print(f"import {m:<6} median {v['import_s']['median']:.2f} s of {v['starts']}")
    for e, v in out["calibration"]["engines"].items():
        print(
            f"calib {e:<9} {v['process_s']['min']:.2f} s min, share mf6 {v['run_share']['median']:.2f}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
