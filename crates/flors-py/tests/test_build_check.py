"""The comparisons behind the build tests, and the planted faults that show each one can
fail. One build script (test_build_cases*.py) runs with FloPy and with flors; then:

- ``compare_inputs`` loads both written folders with FloPy 3.12.0's own loader and
  requires every variable of every package, name files and child packages included, to
  hold the same value, number by number (words compared without case, since FloPy writes
  some valid words in lower case);
- ``compare_outputs`` runs MODFLOW 6 on both and requires every output file but the
  listing files (which carry run times) to be the same bytes, and reads the heads and
  budgets back with FloPy.

FloPy rounds reals to 8 decimals when it writes; flors writes every bit. So that the two
folders can hold the same numbers, FloPy's side is set to write 17 decimals in E format
(``float_precision`` and ``set_sci_note_lower_thres``, FloPy's own settings), and headers
are off on FloPy's side. flors always writes its one-line header, which is a comment.
"""

import os
import subprocess
from pathlib import Path

import flopy
import flors
import numpy as np
import pytest
from conftest import MF6
from test_build_cases import data01


def exact(sim):
    """FloPy's writer set to keep every bit of a real."""
    sim.simulation_data.float_precision = 17
    sim.simulation_data.set_sci_note_lower_thres(float("inf"))
    return sim


def build_pair(case, root, fault=1.0):
    """The case built and written with flors and with FloPy: (flors folder, FloPy folder)."""
    ws_a, ws_b = Path(root) / "flors", Path(root) / "flopy"
    a = case(flors, os.fspath(ws_a), MF6, fault)
    a.write_simulation()
    b = case(flopy, os.fspath(ws_b), MF6)
    b.simulation_data.write_headers = False
    exact(b).write_simulation(silent=True)
    return ws_a, ws_b


def _norm(v):
    """A loaded value in a form two loads can be compared in: words lower case, arrays
    and records as nested tuples, numbers as they are."""
    if isinstance(v, dict):
        return {k: _norm(x) for k, x in v.items()}
    if isinstance(v, np.ndarray) and v.dtype.names:
        return (tuple(v.dtype.names), tuple(tuple(_norm(x) for x in r) for r in v.tolist()))
    if isinstance(v, np.ndarray):
        return ("array", v.shape, v.dtype.kind, v.tobytes() if v.dtype.kind != "O" else str(v))
    if isinstance(v, (list, tuple)):
        return tuple(_norm(x) for x in v)
    if isinstance(v, str):
        return v.lower()
    if isinstance(v, np.generic):
        return v.item()
    return v


def _count(v):
    if isinstance(v, dict):
        return sum(_count(x) for x in v.values())
    if isinstance(v, np.ndarray) and v.dtype.names:
        return sum(_count(x) for r in v.tolist() for x in r)
    if isinstance(v, np.ndarray):
        return v.size if v.dtype.kind in "fiub" else 0
    if isinstance(v, (list, tuple)):
        return sum(_count(x) for x in v)
    return 1 if isinstance(v, (int, float, np.number)) and not isinstance(v, bool) else 0


def _packages(sim):
    out = [sim.name_file, *sim.get_package()]
    for name in sim.model_names:
        m = sim.get_model(name)
        out += [m.name_file, *m.packagelist]
    return out


def input_values(ws):
    """(file, block, variable) to its value, for every package FloPy loads from ``ws``."""
    sim = flopy.mf6.MFSimulation.load(sim_ws=os.fspath(ws), verbosity_level=0)
    values, numbers = {}, 0
    for p in _packages(sim):
        for bname, block in p.blocks.items():
            for dname, data in block.datasets.items():
                v = data.get_data()
                values[(p.filename.lower(), bname, dname)] = _norm(v)
                numbers += _count(v)
    return values, numbers


def compare_inputs(ws_a, ws_b):
    """Require both folders to hold the same input values; the count of numbers. The
    rows of a model name file are compared in any order: after ``remove_package`` FloPy
    writes the rows left in reverse order, and flors keeps their order."""
    a, n = input_values(ws_a)
    b, _ = input_values(ws_b)
    assert sorted(a) == sorted(b), sorted(set(a) ^ set(b))[:10]
    for v in (a, b):
        for k in v:
            if k[1] == "packages":
                v[k] = (v[k][0], tuple(sorted(v[k][1])))
    differ = [k for k in b if a[k] != b[k]]
    assert not differ, f"{len(differ)} variables differ, first {differ[:5]}"
    return n


def run(ws):
    """Run MODFLOW 6 in ``ws``; the files it wrote."""
    before = set(os.listdir(ws))
    res = subprocess.run([MF6], cwd=ws, capture_output=True, text=True, check=False)
    assert "Normal termination" in res.stdout, f"MODFLOW 6 failed in {ws}"
    return sorted(set(os.listdir(ws)) - before)


def compare_outputs(ws_a, ws_b):
    """Run both; require every output file but listing files to be equal, byte for byte.
    Returns (files compared, head values read back, budget records read back)."""
    out_a, out_b = run(ws_a), run(ws_b)
    assert out_a == out_b
    files = [f for f in out_a if not f.endswith(".lst")]
    for f in files:
        assert (Path(ws_a) / f).read_bytes() == (Path(ws_b) / f).read_bytes(), f
    heads = budgets = 0
    for f in files:
        ext = Path(f).suffix.lower()
        if (Path(ws_a) / f).stat().st_size == 0:
            continue
        if ext in (".hds", ".ucn"):
            r = flopy.utils.HeadFile(Path(ws_a) / f, text=_first_text(Path(ws_a) / f))
            heads += int(np.asarray(r.get_alldata()).size)
            r.close()
        elif ext in (".cbc", ".cbb", ".bud"):
            r = flopy.utils.CellBudgetFile(Path(ws_a) / f, precision="double")
            budgets += len(r.recordarray)
            r.close()
    assert heads + budgets > 0, "no head or budget file was compared"
    return len(files), heads, budgets


def _first_text(path):
    """The record label of a head-like file (CONCENTRATION, TEMPERATURE)."""
    with open(path, "rb") as f:
        f.seek(24)
        return f.read(16).decode().strip()


def test_planted_input_fault_is_caught(scratch):
    ws_a, ws_b = build_pair(data01, scratch, fault=1.0 + 2.0**-40)
    with pytest.raises(AssertionError, match="differ"):
        compare_inputs(ws_a, ws_b)


def test_planted_output_fault_is_caught(scratch):
    ws_a, ws_b = build_pair(data01, scratch, fault=1.0 + 2.0**-40)
    with pytest.raises(AssertionError):
        compare_outputs(ws_a, ws_b)


def test_a_missing_package_is_caught(scratch):
    ws_a, ws_b = build_pair(data01, scratch)
    (Path(ws_a) / "tutorial01.oc").unlink()
    nam = Path(ws_a) / "tutorial01.nam"
    nam.write_text("".join(ln for ln in nam.read_text().splitlines(True) if ".oc" not in ln))
    with pytest.raises(AssertionError):
        compare_inputs(ws_a, ws_b)
