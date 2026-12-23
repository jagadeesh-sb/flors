"""What else is running on the machine, recorded before each timed repeat.

    python bench/scripts/machine.py            # print one snapshot as JSON
    python bench/scripts/machine.py --wait 20  # wait up to 20 minutes for a quiet machine

A machine counts as busy while any mf6, cargo or rustc process runs, or while the
CPU is more than BUSY_CPU percent used. Needs psutil.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import sys
import time
from datetime import datetime

import psutil

WATCH = ("mf6", "cargo", "rustc", "python")
HEAVY = ("mf6", "cargo", "rustc")
BUSY_CPU = 25.0


def _name(p: psutil.Process) -> str:
    try:
        return p.name().lower().removesuffix(".exe")
    except (psutil.NoSuchProcess, psutil.AccessDenied):
        return ""


def snapshot(cpu_seconds: float = 3.0) -> dict:
    """Process counts, CPU use over `cpu_seconds` and free memory, with the time."""
    me = os.getpid()
    names = [_name(p) for p in psutil.process_iter() if p.pid != me]
    counts = {w: names.count(w) for w in WATCH}
    cpu = psutil.cpu_percent(interval=cpu_seconds)
    mem = psutil.virtual_memory()
    return {
        "time": datetime.now().astimezone().isoformat(timespec="seconds"),
        "processes": counts,
        "cpu_percent": cpu,
        "free_memory_gb": round(mem.available / 1e9, 2),
        "busy": any(counts[h] for h in HEAVY) or cpu > BUSY_CPU,
    }


def cpu_name() -> str:
    """The processor's marketing name on Windows; platform.processor() elsewhere."""
    try:
        import winreg

        key = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, key) as k:
            return str(winreg.QueryValueEx(k, "ProcessorNameString")[0]).strip()
    except OSError:
        return platform.processor()


def machine() -> dict:
    """The machine the timings ran on."""
    mem = psutil.virtual_memory()
    return {
        "cpu": cpu_name(),
        "logical_cpus": os.cpu_count(),
        "memory_gib": round(mem.total / 2**30, 1),
        "os": platform.platform(),
        "python": platform.python_version(),
    }


def wait_quiet(minutes: float, log=print) -> dict:
    """Wait until the machine is not busy, at most `minutes`; returns the record of the
    first and last snapshot and how long it waited."""
    start = time.monotonic()
    first = snapshot()
    last = first
    while last["busy"] and time.monotonic() - start < minutes * 60:
        log(f"busy: {last['processes']}, cpu {last['cpu_percent']}%; waiting")
        time.sleep(30)
        last = snapshot()
    return {
        "before_wait": first,
        "at_start": last,
        "waited_s": round(time.monotonic() - start, 1),
        "still_busy": last["busy"],
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--wait", type=float, default=0.0, help="minutes to wait at most")
    a = ap.parse_args()
    out = wait_quiet(a.wait) if a.wait else snapshot()
    print(json.dumps(dict(out, machine=machine()), indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
