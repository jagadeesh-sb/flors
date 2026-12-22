"""Run MODFLOW 6 on a simulation chain, and keep runs in the golden cache.

Cache layout, shared with crates/flors/tests/golden/harness/cache.rs:

    <FLORS_GOLDEN_CACHE>/<example>/<key>/original/...       outputs of the untouched input
    <FLORS_GOLDEN_CACHE>/<example>/<key>/original.json      {"status": "ok", "mf6_s": {...}}
    <FLORS_GOLDEN_CACHE>/<example>/<key>/flopy-input/...    the input FloPy wrote
    <FLORS_GOLDEN_CACHE>/<example>/<key>/flopy-output/...   outputs of FloPy's input
    <FLORS_GOLDEN_CACHE>/<example>/<key>/flopy.json

<key> is golden_fnv.tree_key of the example's input folder, so a changed example
gets a fresh entry. Only successful runs are kept: a failed or timed-out run is
run again next time. A folder appears under its final name only once it is
complete (written under a temporary name, then renamed).
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import time
import uuid
from pathlib import Path

DEFAULT_TIMEOUT = 1800.0


def cache_root() -> Path:
    """FLORS_GOLDEN_CACHE, or %LOCALAPPDATA%/flors/golden-cache."""
    env = os.environ.get("FLORS_GOLDEN_CACHE")
    if env:
        return Path(env)
    base = os.environ.get("LOCALAPPDATA") or str(Path.home() / ".cache")
    return Path(base) / "flors" / "golden-cache"


def entry(example: str, key: str) -> Path:
    """Cache folder of one example at one input hash."""
    return cache_root() / example / key


def timeout() -> float:
    """Longest single mf6 run in seconds (FLORS_GOLDEN_TIMEOUT)."""
    return float(os.environ.get("FLORS_GOLDEN_TIMEOUT", DEFAULT_TIMEOUT))


def run_mf6(mf6: str, ws: Path, slots) -> tuple[bool, float, str]:
    """Run mf6 in `ws` holding one of the shared `slots`; (normal termination, seconds,
    reason when not)."""
    log = ws / "mf6.stdout"
    with slots:
        t0 = time.perf_counter()
        try:
            with open(log, "wb") as out:
                subprocess.run(
                    [mf6],
                    cwd=ws,
                    stdout=out,
                    stderr=subprocess.STDOUT,
                    timeout=timeout(),
                    check=False,
                )
        except subprocess.TimeoutExpired:
            return False, time.perf_counter() - t0, f"took more than {timeout():.0f} s"
        secs = time.perf_counter() - t0
    text = log.read_text(errors="replace")
    log.unlink()
    if "Normal termination" in text:
        return True, secs, ""
    tail = [ln.strip() for ln in text.splitlines() if ln.strip()][-3:]
    return False, secs, "did not terminate normally: " + " | ".join(tail)


def run_chain(mf6: str, root: Path, sims: list[str], slots) -> dict:
    """Run each simulation folder of `sims` (relative to the folder holding the example)
    in order, stopping at the first failure."""
    times = {}
    for s in sims:
        ok, secs, why = run_mf6(mf6, root / s, slots)
        times[s] = secs
        if not ok:
            return {"status": "run_failed", "error": f"{s}: {why}", "mf6_s": times}
    return {"status": "ok", "mf6_s": times}


def outputs(run_root: Path, inputs: set[str]) -> list[str]:
    """Files under `run_root` that are not inputs, as sorted relative paths. Listing
    files are left out: they hold run dates and times."""
    out = []
    for d, _, files in os.walk(run_root):
        for f in files:
            rel = (Path(d) / f).relative_to(run_root).as_posix()
            if rel not in inputs and not rel.lower().endswith(".lst"):
                out.append(rel)
    return sorted(out)


def store(
    dst: Path,
    src_root: Path,
    files: list[str],
    meta: dict,
    name: str,
    replace: bool = False,
) -> None:
    """Move `files` from `src_root` into cache folder `dst/name`, then write
    `dst/name.json`. Without `replace`, another process that got there first wins."""
    dst.mkdir(parents=True, exist_ok=True)
    if replace:
        (dst / f"{name}.json").unlink(missing_ok=True)
        shutil.rmtree(dst / name, ignore_errors=True)
    tmp = dst / f"{name}.tmp-{uuid.uuid4().hex[:8]}"
    for rel in files:
        to = tmp / rel
        to.parent.mkdir(parents=True, exist_ok=True)
        try:
            os.replace(src_root / rel, to)
        except OSError:
            shutil.copy2(src_root / rel, to)
    tmp.mkdir(parents=True, exist_ok=True)
    try:
        os.rename(tmp, dst / name)
    except OSError:
        shutil.rmtree(tmp, ignore_errors=True)
        return
    meta = dict(meta, files=files)
    (dst / f"{name}.json").write_text(json.dumps(meta, indent=1))


def load_meta(dst: Path, name: str) -> dict | None:
    """The metadata of a complete cache folder, or None."""
    p = dst / f"{name}.json"
    if not p.is_file() or not (dst / name).is_dir():
        return None
    meta = json.loads(p.read_text())
    return meta if meta.get("status") == "ok" else None


def original_run(mf6, src: Path, example, sims, key, work: Path, slots) -> dict:
    """Outputs of the untouched example: from the cache, or run now and cached."""
    dst = entry(example, key)
    meta = load_meta(dst, "original")
    if meta is not None:
        return dict(meta, cached=True)
    run = work / "original"
    shutil.rmtree(run, ignore_errors=True)
    shutil.copytree(src / example, run / example)
    inputs = {f"{example}/{r}" for r in _rel_files(src / example)}
    meta = run_chain(mf6, run, sims, slots)
    if meta["status"] == "ok":
        files = outputs(run, inputs)
        store(dst, run, files, meta, "original")
        meta = load_meta(dst, "original") or dict(meta, files=files)
    shutil.rmtree(run, ignore_errors=True)
    return dict(meta, cached=False)


def _rel_files(root: Path) -> list[str]:
    out = []
    for d, _, files in os.walk(root):
        out += [(Path(d) / f).relative_to(root).as_posix() for f in files]
    return out
