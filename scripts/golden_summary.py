"""Read MODFLOW 6 output files with FloPy 3.12.0 and reduce them to series.

A series is one named sequence of values in one file, the unit both this script
and crates/flors/tests/golden/harness/series.rs compare:

- head: dependent-variable files (heads, concentrations, temperatures, stages):
  one series per file, HeadFile.get_data(totim=t) for every t in get_times(),
  shape [ntimes, nlay, nrow, ncol], layers not saved are NaN;
- budget: CellBudgetFile, one series per (text, modelnam, paknam, modelnam2,
  paknam2), get_record(idx) for each record in file order; array records give
  their values, list records give node, node2 (integers) then q and the
  auxiliary columns per entry; shape [records, values or entries];
- grb: MfGrdFile, one series per variable in file order (CHARACTER skipped);
- obs and csv: Mf6Obs (binary or CSV), one series of the whole table, row by row
  with totim first;
- raw: anything else (particle tracks, unreadable files): bytes only.

Readers yield records one at a time, so two files (FloPy's run and the
original) are compared without holding either in memory.
"""

from __future__ import annotations

import math
import struct
from itertools import zip_longest
from pathlib import Path

import golden_fnv as fnv
import numpy as np

SMALL = 32


def _printable(b: bytes) -> bool:
    return len(b) > 0 and all(32 <= c <= 126 for c in b)


def head_text(path: Path) -> str | None:
    """The label of a dependent-variable file when every record has the same one and the
    records tile the file exactly; None otherwise."""
    size, pos, text = path.stat().st_size, 0, None
    with open(path, "rb") as f:
        while pos < size:
            f.seek(pos)
            hdr = f.read(52)
            if len(hdr) < 52:
                return None
            ncol, nrow, ilay = struct.unpack_from("<iii", hdr, 40)
            if not _printable(hdr[24:40]) or ncol <= 0 or nrow <= 0 or ilay <= 0:
                return None
            t = hdr[24:40].decode().strip()
            if text not in (None, t):
                return None
            text = t
            pos += 52 + 8 * ncol * nrow
    return text if pos == size else None


def classify(path: Path) -> str:
    """Which reader a file needs: obs, grb, head, budget, csv or raw."""
    with open(path, "rb") as f:
        start = f.read(64)
    if start.startswith(b"cont "):
        return "obs"
    if start.startswith(b"GRID "):
        return "grb"
    if len(start) >= 52 and head_text(path):
        return "head"
    # Binary kstp and kper, then the budget term's name: text files are not budgets.
    if len(start) >= 36 and not _printable(start[:8]) and _printable(start[8:24]):
        return "budget"
    if path.suffix.lower() == ".csv":
        return "csv"
    return "raw"


def _num(x: float):
    """JSON-safe number: non-finite values as strings."""
    x = float(x)
    if math.isnan(x):
        return "nan"
    if math.isinf(x):
        return "inf" if x > 0 else "-inf"
    return x


def head_records(path: Path):
    """(series, shape, words, floats) for each time of a dependent-variable file."""
    from flopy.utils import HeadFile

    text = head_text(path)
    h = HeadFile(path, text=text, precision="double")
    times = h.get_times()
    shape = [len(times), int(h.nlay), int(h.nrow), int(h.ncol)]
    for t in times:
        a = h.get_data(totim=t)
        yield text, shape, fnv.float_words(a), a
    h.close()


def budget_records(path: Path):
    """(series, None, words, floats) for each budget record."""
    from flopy.utils import CellBudgetFile

    c = CellBudgetFile(path, precision="double")
    names = ("text", "modelnam", "paknam", "modelnam2", "paknam2")
    for idx, r in enumerate(c.recordarray):
        key = "|".join(r[k].decode().strip() for k in names)
        rec = c.get_record(idx)
        if rec.dtype.names is None:
            yield key, None, fnv.float_words(rec), rec
            continue
        cols = rec.dtype.names
        words = [
            fnv.int_words(rec[n]) if n in ("node", "node2") else fnv.float_words(rec[n])
            for n in cols
        ]
        floats = [
            np.asarray(rec[n], dtype=np.float64)
            for n in cols
            if n not in ("node", "node2")
        ]
        yield key, None, np.stack(words, axis=1).ravel(), np.stack(floats, axis=1)
    c.close()


def grb_records(path: Path):
    """(series, shape, words, floats) for each numeric grid variable."""
    from flopy.mf6.utils import MfGrdFile

    g = MfGrdFile(str(path), verbose=False)
    for key in g._recordkeys:
        dt = g._recorddict[key][0]
        if dt is str:
            continue
        v = np.asarray(g._datadict[key])
        words = fnv.int_words(v) if dt == np.int32 else fnv.float_words(v)
        yield key, [int(v.size)], words, v.astype(np.float64)


def table_records(path: Path, binary: bool):
    """(series, shape, words, floats) for a whole observation or CSV table."""
    from flopy.utils import Mf6Obs

    d = Mf6Obs(str(path), isBinary=binary).get_data()
    a = np.stack([np.asarray(d[n], dtype=np.float64) for n in d.dtype.names], axis=1)
    yield "table", [int(a.shape[0]), int(a.shape[1])], fnv.float_words(a), a


READERS = {
    "head": head_records,
    "budget": budget_records,
    "grb": grb_records,
    "obs": lambda p: table_records(p, True),
    "csv": lambda p: table_records(p, False),
}


class Series:
    """One series: word hash, float statistics and, while small, its values."""

    def __init__(self, name: str):
        self.name, self.h, self.words, self.nrec, self.rows = name, fnv.BASIS, 0, 0, 0
        self.lo, self.hi, self.total, self.nan, self.nfloat = (
            math.inf,
            -math.inf,
            0.0,
            0,
            0,
        )
        self.small: list[float] = []
        self.shape: list[int] | None = None

    def add(self, shape, words: np.ndarray, floats: np.ndarray) -> None:
        """Add one record."""
        self.h = fnv.fold(self.h, words)
        self.words += int(words.size)
        self.nrec += 1
        f = np.asarray(floats, dtype=np.float64)
        self.rows += int(f.shape[0]) if f.ndim == 2 else int(f.size)
        f = f.ravel()
        self.nfloat += int(f.size)
        ok = f[~np.isnan(f)]
        self.nan += int(f.size - ok.size)
        if ok.size:
            self.lo, self.hi = (
                min(self.lo, float(ok.min())),
                max(self.hi, float(ok.max())),
            )
            self.total += float(ok.sum())
        if self.nfloat <= SMALL:
            self.small += f.tolist()
        self.shape = shape if shape is not None else [self.nrec, self.rows]

    def to_json(self) -> dict:
        """The stored form; full values only for small series."""
        d = {
            "name": self.name,
            "shape": self.shape,
            "words": self.words,
            "hash": fnv.hex64(self.h),
            "min": _num(self.lo),
            "max": _num(self.hi),
            "sum": _num(self.total),
            "nan": self.nan,
        }
        if self.nfloat <= SMALL:
            d["values"] = [_num(x) for x in self.small]
        return d


class Diff:
    """Difference of one series from the same series of the original run."""

    def __init__(self):
        self.h = fnv.BASIS
        self.d = {"max_abs": 0.0, "max_rel": 0.0, "n_diff": 0, "nan_mismatch": 0}

    def add(self, words, floats, owords, ofloats) -> None:
        """Fold one pair of records."""
        self.h = fnv.fold(self.h, owords)
        x = np.asarray(floats, dtype=np.float64).ravel()
        y = np.asarray(ofloats, dtype=np.float64).ravel()
        if "structure" in self.d:
            return
        if x.shape != y.shape or words.shape != owords.shape:
            self.d = {
                "structure": f"a record has {x.size} values, the original {y.size}"
            }
            return
        if np.array_equal(words, owords):
            return
        nx, ny = np.isnan(x), np.isnan(y)
        both = ~nx & ~ny
        dd = np.abs(x[both] - y[both])
        if dd.size:
            rel = dd / np.maximum(np.abs(y[both]), np.finfo(float).tiny)
            self.d["max_abs"] = max(self.d["max_abs"], float(dd.max()))
            self.d["max_rel"] = max(self.d["max_rel"], float(rel.max()))
        self.d["n_diff"] += int(
            np.count_nonzero(fnv.float_words(x) != fnv.float_words(y))
        )
        self.d["nan_mismatch"] += int(np.count_nonzero(nx != ny))

    def to_json(self) -> dict:
        """Hash of the original's series and the difference."""
        return {
            "original_hash": fnv.hex64(self.h),
            "diff": {
                k: _num(v) if isinstance(v, float) else v for k, v in self.d.items()
            },
        }


def summarize(path: Path) -> dict:
    """The stored form of one output file; a file FloPy cannot read is kept as raw."""
    out = {
        "size": path.stat().st_size,
        "bytes_fnv": fnv.hash_file(path),
        "kind": classify(path),
    }
    series: dict[str, Series] = {}
    if out["kind"] != "raw":
        try:
            for name, shape, words, floats in READERS[out["kind"]](path):
                series.setdefault(name, Series(name)).add(shape, words, floats)
        except Exception as e:  # noqa: BLE001 - any reader failure makes the file raw
            out["reader_error"] = f"{out['kind']}: {type(e).__name__}: {e}"[:300]
            out["kind"], series = "raw", {}
    out["series"] = [s.to_json() for s in series.values()]
    return out


def compare(path: Path, original: Path, kind: str) -> dict:
    """Per series of `path`, the original's hash and the difference; or an error when the
    two files do not hold the same records."""
    out: dict = {"original_bytes_fnv": fnv.hash_file(original)}
    if kind == "raw":
        return out
    diffs: dict[str, Diff] = {}
    try:
        for a, b in zip_longest(READERS[kind](path), READERS[kind](original)):
            if a is None or b is None or a[0] != b[0]:
                raise ValueError("the two files hold different records")
            diffs.setdefault(a[0], Diff()).add(a[2], a[3], b[2], b[3])
    except Exception as e:  # noqa: BLE001 - recorded in the reference
        out["compare_error"] = f"{type(e).__name__}: {e}"[:300]
        return out
    out["by_series"] = {k: d.to_json() for k, d in diffs.items()}
    return out
