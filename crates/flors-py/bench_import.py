"""Time flors against FloPy from Python: import in a fresh process, and reading one head
file 100 times (open, then every array). Writes results/python_times.json next to this file.

    python bench_import.py [--runs 15] [--reads 100]

Needs FLORS_MF6 (or the default path below) to produce the head file from ex-gwf-advtidal.
"""

import argparse
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

MF6_HOME = Path(r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64")
MF6 = os.environ.get("FLORS_MF6", str(MF6_HOME / "bin" / "mf6.exe"))
EXAMPLES = Path(os.environ.get("FLORS_EXAMPLES", MF6_HOME / "examples"))
EXAMPLE, HEADS = "ex-gwf-advtidal", "ex-gwf-advtidal.hds"
OUT = Path(__file__).resolve().parent / "results" / "python_times.json"

IMPORT = "import time; t = time.perf_counter(); import {0}; print(time.perf_counter() - t)"
READ = """
import time, warnings
warnings.simplefilter("ignore")
from {0} import HeadFile
t = time.perf_counter()
for _ in range({1}):
    HeadFile({2!r}).get_alldata()
print(time.perf_counter() - t)
"""


def _python(code):
    """Seconds printed by ``code`` run in a new interpreter, plus that process's wall time."""
    t = time.perf_counter()
    res = subprocess.run([sys.executable, "-c", code], capture_output=True, text=True, check=True)
    return float(res.stdout.strip().splitlines()[-1]), time.perf_counter() - t


def _summary(values):
    return {"median": statistics.median(values), "min": min(values), "max": max(values)}


def _imports(module, runs):
    inside, wall = zip(*(_python(IMPORT.format(module)) for _ in range(runs)))
    return {"runs": runs, "import_s": _summary(inside), "process_wall_s": _summary(wall)}


def _reads(module, path, reads, runs):
    times = [_python(READ.format(module, reads, str(path)))[0] for _ in range(runs)]
    return {"reads_per_run": reads, "runs": runs, "total_s": _summary(times)}


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--runs", type=int, default=15)
    ap.add_argument("--reads", type=int, default=100)
    args = ap.parse_args()
    # Imported here, not at the top, so the timed child processes are the only cold imports.
    import flopy
    import flors

    work = Path(tempfile.mkdtemp(prefix="flors_bench_"))
    try:
        ws = work / EXAMPLE
        shutil.copytree(EXAMPLES / EXAMPLE, ws)
        res = subprocess.run([MF6], cwd=ws, capture_output=True, text=True, check=False)
        if "Normal termination" not in res.stdout:
            raise SystemExit(f"mf6 failed in {ws}")
        heads = ws / HEADS
        h = flors.HeadFile(heads)
        out = {
            "python": platform.python_version(),
            "platform": platform.platform(),
            "flopy": flopy.__version__,
            "flors": flors.__version__,
            "head_file": {
                "name": HEADS,
                "bytes": heads.stat().st_size,
                "records": len(h.recordarray),
                "shape": [h.nlay, h.nrow, h.ncol],
            },
            # numpy alone is the floor: both packages import it.
            "import": {m: _imports(m, args.runs) for m in ("numpy", "flors", "flopy")},
            "read_heads": {m: _reads(m, heads, args.reads, 5) for m in ("flors", "flopy.utils")},
        }
    finally:
        shutil.rmtree(work, ignore_errors=True)
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text(json.dumps(out, indent=2) + "\n")
    print(json.dumps(out, indent=2))


if __name__ == "__main__":
    main()
