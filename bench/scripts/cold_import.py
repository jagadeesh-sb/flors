"""Time a cold import of numpy, flors and FloPy, each in a fresh Python process.

    python bench/scripts/cold_import.py --out bench/results/runs/<run>/import.json [--runs 10]

The three are taken in turn (numpy, flors, flopy, numpy, ...) so a busy spell on the
machine falls on all of them alike. numpy is the floor: both packages import it.
`import_s` is timed inside the child around the import statement; `process_s` is the
wall time of the whole child process, from start to exit, as a script would see it.
"""

from __future__ import annotations

import argparse
import json
import statistics
import subprocess
import sys
import time
from datetime import datetime
from pathlib import Path

MODULES = ("numpy", "flors", "flopy")
CODE = (
    "import time; t = time.perf_counter(); import {0}; print(time.perf_counter() - t)"
)


def once(module: str) -> tuple[float, float]:
    """(seconds inside the import, seconds of the whole process)."""
    t = time.perf_counter()
    res = subprocess.run(
        [sys.executable, "-c", CODE.format(module)],
        capture_output=True,
        text=True,
        check=True,
    )
    return float(res.stdout.strip().splitlines()[-1]), time.perf_counter() - t


def stats(values: list[float]) -> dict:
    return {
        "values": values,
        "min": min(values),
        "median": statistics.median(values),
        "max": max(values),
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--runs", type=int, default=10)
    ap.add_argument("--out", type=Path, required=True)
    a = ap.parse_args()
    got: dict[str, list[tuple[float, float]]] = {m: [] for m in MODULES}
    for _ in range(a.runs):
        for m in MODULES:
            got[m].append(once(m))
    where = subprocess.run(
        [sys.executable, "-c", "import flors; print(flors.__file__)"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    doc = {
        "date": datetime.now().astimezone().date().isoformat(),
        "runs": a.runs,
        "flors_from": where,
        "modules": {
            m: {
                "import_s": stats([x for x, _ in v]),
                "process_s": stats([y for _, y in v]),
            }
            for m, v in got.items()
        },
    }
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text(json.dumps(doc, indent=1))
    for m, v in doc["modules"].items():
        i, p = v["import_s"], v["process_s"]
        print(
            f"{m:<6} import median {i['median']:.2f} s, process median {p['median']:.2f} s"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
