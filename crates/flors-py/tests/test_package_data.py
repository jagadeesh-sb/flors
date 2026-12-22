"""Package data read from the official example inputs, against FloPy 3.12.0: list columns,
one-based ids and records. No model runs; edits are written to a scratch folder."""

import flopy
import flors
import numpy as np
import pytest
from conftest import EXAMPLES


def _pair(example):
    ws = EXAMPLES / example
    if not ws.exists():
        pytest.skip(f"no example {ws}")
    ours = flors.MFSimulation.load(sim_ws=ws)
    theirs = flopy.mf6.MFSimulation.load(sim_ws=ws, verbosity_level=0)
    return ours, theirs


def _value(v):
    """One list entry in a form both libraries agree on: None and NaN are the same gap,
    numbers compare as floats and words ignore case."""
    if v is None or (isinstance(v, float) and np.isnan(v)):
        return None
    if isinstance(v, (int, float, np.integer, np.floating)) and not isinstance(v, bool):
        return float(v)
    if isinstance(v, str):
        return v.lower()
    return v


def assert_rows(got, want):
    """Same field names and the same entries, row by row."""
    assert got.dtype.names == want.dtype.names
    assert [tuple(map(_value, r)) for r in got.tolist()] == [
        tuple(map(_value, r)) for r in want.tolist()
    ]


def _section(path, block):
    lines = path.read_text().lower().splitlines()
    start = lines.index(f"begin {block}")
    return [ln.split() for ln in lines[start + 1 : lines.index(f"end {block}")]]


@pytest.mark.parametrize("name", ["packagedata", "connectiondata"])
def test_sfr_reach_lists_match_flopy(name):
    a, b = _pair("ex-gwf-sfr-p01")
    assert_rows(
        getattr(a.get_model().sfr, name).get_data(), getattr(b.get_model().sfr, name).get_data()
    )


def test_flopy_connectiondata_writes_the_file_rows(scratch):
    """Downstream reaches are negative; FloPy's zero-based values must write them back."""
    a, b = _pair("ex-gwf-sfr-p01")
    want = b.get_model().sfr.connectiondata.get_data()
    rows = [tuple(int(v) for v in r if not np.isnan(v)) for r in want.tolist()]
    a.get_model().sfr.connectiondata.set_data(rows)
    a.set_sim_path(scratch)
    a.write_simulation()
    name = "ex-gwf-sfr-p01.sfr"
    written = _section(scratch / name, "connectiondata")
    assert written == _section(EXAMPLES / "ex-gwf-sfr-p01" / name, "connectiondata")
