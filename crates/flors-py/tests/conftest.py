"""Run five official MODFLOW 6 examples once per session (DIS, DISV, DISU, GWT, GWE) and
hand their output folders to the tests, which read them with FloPy 3.12.0 and with flors.

FLORS_MF6 names mf6.exe and FLORS_EXAMPLES the examples folder (defaults below). At most
two mf6 processes run at once because the machine is shared. The folders are deleted at
the end of the session.
"""

import gc
import os
import shutil
import subprocess
import tempfile
import warnings
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import pytest

MF6_HOME = Path(r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64")
MF6 = os.environ.get("FLORS_MF6", str(MF6_HOME / "bin" / "mf6.exe"))
EXAMPLES = Path(os.environ.get("FLORS_EXAMPLES", MF6_HOME / "examples"))
# The DISU example saves no observations and no budget; the patched files add them.
PATCHES = Path(__file__).resolve().parents[2] / "flors" / "tests" / "fixtures" / "readers"

CASES = {
    "dis": {
        "example": "ex-gwf-advtidal",
        "heads": [("ex-gwf-advtidal.hds", "head")],
        "budgets": ["ex-gwf-advtidal.cbc"],
        "grbs": ["ex-gwf-advtidal.dis.grb"],
        "lists": [("ex-gwf-advtidal.lst", "VOLUME BUDGET FOR ENTIRE MODEL")],
        "obs_csv": ["ex-gwf-advtidal.ghb.obs.csv", "ex-gwf-advtidal.obs.head.csv"],
        "cells": [(0, 0, 0), (2, 14, 9), (1, 7, 4)],
    },
    "disv": {
        "example": "ex-gwf-u1disv",
        "heads": [("ex-gwf-u1disv.hds", "head")],
        "budgets": ["ex-gwf-u1disv.cbc"],
        "grbs": ["ex-gwf-u1disv.disv.grb"],
        "lists": [("ex-gwf-u1disv.lst", "VOLUME BUDGET FOR ENTIRE MODEL")],
        "cells": [(0, 0, 0), (0, 0, 60), (0, 0, 120)],
    },
    "disu": {
        "example": "ex-gwf-rad-disu",
        "patches": ["ex-gwf-rad-disu.obs", "ex-gwf-rad-disu.oc"],
        "heads": [("ex-gwf-rad-disu.hds", "head")],
        "budgets": ["ex-gwf-rad-disu.cbc"],
        "grbs": ["ex-gwf-rad-disu.disu.grb"],
        "lists": [("ex-gwf-rad-disu.lst", "VOLUME BUDGET FOR ENTIRE MODEL")],
        "obs_csv": ["ex-gwf-rad-disu.obs.head.csv"],
        "obs_bin": ["ex-gwf-rad-disu.obs.head.bin"],
        "budget_csv": ["ex-gwf-rad-disu.bud.csv"],
        "cells": [(0, 0, 0), (0, 0, 12), (0, 0, 549)],
    },
    "gwt": {
        "example": "ex-gwt-mt3dms-p01a",
        "heads": [("gwt-p01-mf6.ucn", "concentration"), ("gwf-p01-mf6.hds", "head")],
        "budgets": ["gwt-p01-mf6.cbc", "gwf-p01-mf6.cbc"],
        "grbs": ["gwf-p01-mf6.dis.grb"],
        "lists": [
            ("gwt-p01-mf6.lst", "MASS BUDGET FOR ENTIRE MODEL"),
            ("gwf-p01-mf6.lst", "VOLUME BUDGET FOR ENTIRE MODEL"),
        ],
        "cells": [(0, 0, 0), (0, 0, 50), (0, 0, 100)],
    },
    "gwe": {
        "example": "ex-gwe-danckwerts",
        "heads": [
            ("gwe-danckwerts.ucn", "temperature"),
            ("gwe-danckwerts.uze.bin", "temperature"),
            ("gwf-danckwerts.uzfwc.bin", "water-content"),
        ],
        "budgets": ["gwe-danckwerts.cbc", "gwe-danckwerts.uze.bud", "gwf-danckwerts.uzf.bud"],
        "grbs": ["gwf-danckwerts.dis.grb"],
        "lists": [
            ("gwe-danckwerts.lst", "ENERGY BUDGET FOR ENTIRE MODEL"),
            ("gwf-danckwerts.lst", "VOLUME BUDGET FOR ENTIRE MODEL"),
        ],
        "cells": [(0, 0, 0), (50, 0, 0), (100, 0, 0), (0, 0, 50), (0, 0, 99)],
    },
}


def files(kind):
    """(case, file[, extra]) for every file of one kind, as pytest parameters."""
    out = []
    for name, case in CASES.items():
        for f in case.get(kind, []):
            row = (name, *f) if isinstance(f, tuple) else (name, f)
            out.append(pytest.param(*row, id=f"{name}-{row[1]}"))
    return out


def _run(name, case, root):
    ws = root / name
    shutil.copytree(EXAMPLES / case["example"], ws)
    for p in case.get("patches", []):
        shutil.copy(PATCHES / p, ws / p)
    res = subprocess.run([MF6], cwd=ws, capture_output=True, text=True, check=False)
    if "Normal termination" not in res.stdout:
        raise RuntimeError(f"mf6 failed for {name} in {ws}")
    return name, ws


@pytest.fixture(scope="session")
def runs():
    """Case name to the folder where that example ran."""
    if not Path(MF6).exists():
        pytest.skip(f"no mf6 at {MF6}; set FLORS_MF6")
    root = Path(tempfile.mkdtemp(prefix="flors_py_"))
    try:
        with ThreadPoolExecutor(max_workers=2) as pool:
            done = dict(pool.map(lambda kv: _run(*kv, root), CASES.items()))
        yield done
    finally:
        _remove(root)


def _remove(folder):
    # FloPy readers keep their files open until collected, and Windows will not delete an
    # open file, so collect first and report anything still left behind.
    gc.collect()
    shutil.rmtree(folder, ignore_errors=True)
    if folder.exists():
        warnings.warn(f"could not delete {folder}", stacklevel=2)


@pytest.fixture
def scratch():
    """An empty folder, deleted after the test."""
    d = Path(tempfile.mkdtemp(prefix="flors_py_t_"))
    yield d
    _remove(d)


@pytest.fixture(autouse=True)
def _quiet():
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", DeprecationWarning)
        yield


def assert_same_file(a, b):
    """The two files are equal byte for byte. A bare assert on the bytes would make pytest
    diff whole binary files, which under CI (no truncation) ran for over 40 minutes."""
    x, y = Path(a).read_bytes(), Path(b).read_bytes()
    if x != y:
        at = next((i for i, (p, q) in enumerate(zip(x, y)) if p != q), min(len(x), len(y)))
        raise AssertionError(f"{Path(a).name} differs: {len(x)} vs {len(y)} bytes, first at {at}")


def assert_same(a, b):
    """Exact equality of values, shape and dtype, recursing into lists, tuples and dicts.
    NaN equals NaN; masked arrays must also have the same mask."""
    if isinstance(b, dict):
        assert isinstance(a, dict) and list(a) == list(b)
        for k in b:
            assert_same(a[k], b[k])
        return
    if isinstance(b, (list, tuple)) and not isinstance(b, np.ndarray):
        assert type(a) is type(b) and len(a) == len(b), (type(a), type(b))
        for x, y in zip(a, b):
            assert_same(x, y)
        return
    if isinstance(b, np.ndarray):
        assert isinstance(a, np.ndarray), type(a)
        assert a.shape == b.shape and a.dtype == b.dtype, (a.shape, b.shape, a.dtype, b.dtype)
        assert isinstance(a, np.ma.MaskedArray) == isinstance(b, np.ma.MaskedArray)
        if isinstance(b, np.ma.MaskedArray):
            assert np.array_equal(np.ma.getmaskarray(a), np.ma.getmaskarray(b))
            a, b = a.data, b.data
        if b.dtype.names:
            for n in b.dtype.names:
                assert_same(np.asarray(a[n]), np.asarray(b[n]))
        elif b.dtype.kind == "f":
            assert np.array_equal(a, b, equal_nan=True)
        elif b.dtype.kind == "O":
            assert all(_eq(x, y) for x, y in zip(a.ravel(), b.ravel()))
        else:
            assert np.array_equal(a, b)
        return
    assert _kind(a) == _kind(b) and _eq(a, b), (a, b, type(a), type(b))


def _kind(x):
    """Scalars compare by kind: numpy.float64 is a Python float, and numpy.int32 stands in
    for int wherever FloPy passes header values through, so only the kind must agree."""
    if isinstance(x, (bool, np.bool_)):
        return "bool"
    if isinstance(x, (int, np.integer)):
        return "int"
    if isinstance(x, (float, np.floating)):
        return "float"
    return type(x)


def _eq(x, y):
    if isinstance(x, float) and isinstance(y, float) and np.isnan(x) and np.isnan(y):
        return True
    return bool(np.all(x == y))
