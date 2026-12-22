"""One example through FloPy 3.12.0: load, write, run, read; called by golden.py in a
fresh process per example, so the FloPy import time is a cold import.

Only the standard library is imported at module level: the first import the task
does is FloPy's, timed.
"""

from __future__ import annotations

import os
import shutil
import threading
import time
import traceback
from pathlib import Path


def _error(e: BaseException) -> str:
    """The exception as one short line, with the source line that raised it."""
    tb = traceback.extract_tb(e.__traceback__)
    where = f" ({Path(tb[-1].filename).name}:{tb[-1].lineno})" if tb else ""
    return f"{type(e).__name__}: {e}{where}"[:500]


def _files(root: Path) -> set[str]:
    out = set()
    for d, _, files in os.walk(root):
        out |= {(Path(d) / f).relative_to(root).as_posix() for f in files}
    return out


def flopy_write(src: Path, dst: Path, sims: list[str], times: dict) -> tuple[str, str]:
    """Load each simulation with FloPy and write it under `dst`; (status, error)."""
    import flopy

    for s in sims:
        t0 = time.perf_counter()
        try:
            sim = flopy.mf6.MFSimulation.load(
                sim_ws=str(src / s), verbosity_level=0, write_headers=False
            )
        except Exception as e:  # noqa: BLE001 - FloPy failures are results
            return "load_failed", f"{s}: {_error(e)}"
        finally:
            times["load_s"] += time.perf_counter() - t0
        t0 = time.perf_counter()
        try:
            sim.set_sim_path(str(dst / s))
            sim.write_simulation(silent=True)
        except Exception as e:  # noqa: BLE001
            return "write_failed", f"{s}: {_error(e)}"
        finally:
            times["write_s"] += time.perf_counter() - t0
    return "ok", ""


def run(task: dict) -> dict:
    """Process one example; returns its reference document and timings."""
    t0 = time.perf_counter()
    import flopy  # noqa: F401 - timed cold import

    import_s = time.perf_counter() - t0
    import golden_cache as cache
    import golden_fnv as fnv

    ex, sims, mf6, slots = task["example"], task["sims"], task["mf6"], task["slots"]
    src, work = Path(task["examples"]), Path(task["work"]) / ex
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    key = fnv.tree_key(src / ex)
    orig: dict = {}

    def original():
        try:
            orig.update(cache.original_run(mf6, src, ex, sims, key, work, slots))
        except Exception as e:  # noqa: BLE001 - reported in the reference
            orig.update(status="error", error=_error(e))

    # The original runs while FloPy loads, writes and runs its copy.
    thread = threading.Thread(target=original)
    thread.start()
    times = {
        "import_s": import_s,
        "load_s": 0.0,
        "write_s": 0.0,
        "mf6_s": 0.0,
        "read_s": 0.0,
    }
    fp = work / "flopy"
    status, error = flopy_write(src, fp, sims, times)
    written = _files(fp) if status == "ok" else set()
    if status == "ok":
        meta = cache.run_chain(mf6, fp, sims, slots)
        times["mf6_s"] = sum(meta["mf6_s"].values())
        status, error = meta["status"], meta.get("error", "")
    thread.join()
    ref = {
        "example": ex,
        "sims": sims,
        "input_key": key,
        "versions": task["versions"],
        "flopy": {"status": status, "error": error},
        "original": {"status": orig.get("status"), "error": orig.get("error", "")},
    }
    files = {}
    if status == "ok":
        outs = cache.outputs(fp, written)
        t0 = time.perf_counter()
        files = {rel: _summary().summarize(fp / rel) for rel in outs}
        times["read_s"] = time.perf_counter() - t0
        if orig.get("status") == "ok":
            add_original(files, fp, cache.entry(ex, key) / "original")
        _keep(cache, ex, key, fp, sorted(written), outs, times, status)
    ref["files"] = files
    orig_files = set(orig.get("files", [])) if orig.get("status") == "ok" else set()
    ref["only_in_original"] = sorted(orig_files - set(files))
    shutil.rmtree(work, ignore_errors=True)
    times["status"] = status
    times["original_cached"] = bool(orig.get("cached"))
    return {"example": ex, "ref": ref, "times": times}


def _summary():
    import golden_summary

    return golden_summary


def add_original(files: dict, fp: Path, orig_dir: Path) -> None:
    """Add the original run's hashes and the differences to each file's summary."""
    for rel, f in files.items():
        if not (orig_dir / rel).is_file():
            f["original_missing"] = True
            continue
        c = _summary().compare(fp / rel, orig_dir / rel, f["kind"])
        by = c.pop("by_series", {})
        f.update(c)
        for s in f["series"]:
            s.update(by.get(s["name"], {}))


def _keep(cache, ex, key, fp, written, outs, times, status) -> None:
    """Keep FloPy's input and its run's outputs in the cache for the Rust test."""
    dst = cache.entry(ex, key)
    meta = {"status": status, "mf6_s": times["mf6_s"]}
    # Replaced on every run, so the cache always holds what the references describe.
    cache.store(dst, fp, outs, meta, "flopy-output", replace=True)
    cache.store(dst, fp, written, meta, "flopy-input", replace=True)
