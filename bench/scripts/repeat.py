"""One timed repeat: cold imports, FloPy on every example, flors on every example, and the
calibration loop, with a record of what else was running before each step.

    python bench/scripts/repeat.py --run 2026-12-23-r1 [--flors-first]

Writes bench/results/runs/<run>/: import.json, flopy.json, flors.json, golden.log,
calib.json and meta.json. Before it starts it waits up to --wait minutes (default 20)
for a quiet machine (bench/scripts/machine.py), then records what it found.

Set FLORS_MF6. The flors Python package that `import flors` finds is the one timed;
meta.json records its path. TMP is pointed at a private folder so the Rust test's
scratch files cannot meet another checkout's.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from datetime import datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
import machine

GOLDEN_TEST = "every_example_against_flopy_and_the_original"


def step(name: str, cmd: list[str], meta: dict, env: dict, log: Path | None = None):
    """Run one step after a snapshot of the machine; keep its wall time in `meta`."""
    meta["steps"][name] = {"before": machine.snapshot()}
    print(
        f"{datetime.now().astimezone():%H:%M:%S} {name}: {meta['steps'][name]['before']}",
        flush=True,
    )
    t = time.perf_counter()
    if log is None:
        subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    else:
        with open(log, "w", encoding="utf-8") as f:
            subprocess.run(
                cmd, cwd=ROOT, env=env, stdout=f, stderr=subprocess.STDOUT, check=True
            )
    meta["steps"][name]["wall_s"] = time.perf_counter() - t


def git_head() -> str:
    out = subprocess.run(
        ["git", "rev-parse", "HEAD"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    return out.stdout.strip()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--run", required=True, help="folder name under bench/results/runs")
    ap.add_argument("--wait", type=float, default=20.0)
    ap.add_argument("--flors-first", action="store_true")
    ap.add_argument("--n", type=int, default=50, help="calibration-loop iterations")
    a = ap.parse_args()
    if not os.environ.get("FLORS_MF6"):
        sys.exit("set FLORS_MF6")
    out = ROOT / "bench" / "results" / "runs" / a.run
    out.mkdir(parents=True, exist_ok=True)
    tmp = Path(tempfile.gettempdir()) / f"flors_bench_{a.run}"
    tmp.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, TMP=str(tmp), TEMP=str(tmp))
    env["FLORS_BENCH_OUT"] = str(out / "flors.json")
    py = sys.executable
    meta = {
        "run": a.run,
        "machine": machine.machine(),
        "git_head": git_head(),
        "flors_python_from": subprocess.run(
            [py, "-c", "import flors; print(flors.__file__)"],
            capture_output=True,
            text=True,
            env=env,
            check=False,
        ).stdout.strip(),
        "started": datetime.now().astimezone().isoformat(timespec="seconds"),
        "steps": {},
    }
    print(f"waiting up to {a.wait} minutes for a quiet machine", flush=True)
    meta["wait"] = machine.wait_quiet(a.wait)
    flopy = [py, str(HERE / "time_flopy.py"), "--out", str(out / "flopy.json")]
    flors = [
        "cargo",
        "test",
        "--release",
        "-p",
        "flors",
        "--test",
        "golden",
        GOLDEN_TEST,
    ]
    flors += ["--", "--exact", "--nocapture"]
    step(
        "import",
        [py, str(HERE / "cold_import.py"), "--out", str(out / "import.json")],
        meta,
        env,
    )
    order = (
        [("flors", flors), ("flopy", flopy)]
        if a.flors_first
        else [("flopy", flopy), ("flors", flors)]
    )
    for name, cmd in order:
        step(name, cmd, meta, env, out / "golden.log" if name == "flors" else None)
    calib = [
        py,
        str(HERE / "calib_loop.py"),
        "--n",
        str(a.n),
        "--out",
        str(out / "calib.json"),
    ]
    step("calib", calib, meta, env)
    meta["after"] = machine.snapshot()
    meta["finished"] = datetime.now().astimezone().isoformat(timespec="seconds")
    (out / "meta.json").write_text(json.dumps(meta, indent=1))
    print(f"done: {out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
