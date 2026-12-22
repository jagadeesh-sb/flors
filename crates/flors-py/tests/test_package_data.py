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


def _token(t):
    try:
        return float(t)
    except ValueError:
        return t


def _section(path, block):
    """The lines of one block as tokens, numbers as floats and words in lower case."""
    lines = [ln.split() for ln in path.read_text().lower().splitlines()]
    start = lines.index(["begin", *block.split()])
    end = lines.index(["end", *block.split()])
    return [[_token(t) for t in ln] for ln in lines[start + 1 : end]]


def _write(sim, folder, name):
    sim.set_sim_path(folder)
    sim.write_simulation()
    return folder / name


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
    name = "ex-gwf-sfr-p01.sfr"
    written = _section(_write(a, scratch, name), "connectiondata")
    assert written == _section(EXAMPLES / "ex-gwf-sfr-p01" / name, "connectiondata")


@pytest.mark.parametrize("name", ["packages", "perioddata"])
def test_mover_lists_match_flopy(name):
    """A mover inside a model has no model-name columns."""
    a, b = _pair("ex-gwf-lak-p02")
    got, want = getattr(a.get_model().mvr, name).get_data(), getattr(b.get_model().mvr, name)
    want = want.get_data()
    if name == "perioddata":
        got, want = got[0], want[0]
    assert_rows(got, want)


def test_flopy_mover_rows_write_the_file_rows(scratch):
    a, b = _pair("ex-gwf-lak-p02")
    rows = b.get_model().mvr.perioddata.get_data()[0].tolist()
    a.get_model().mvr.perioddata.set_data({0: rows})
    name = "ex-gwf-lak-p02.mvr"
    written = _section(_write(a, scratch, name), "period 1")
    assert written == _section(EXAMPLES / "ex-gwf-lak-p02" / name, "period 1")


@pytest.mark.parametrize("name", ["saverecord", "head_filerecord", "budget_filerecord"])
def test_output_control_records_match_flopy(name):
    """FloPy gives no column to the words every row repeats (SAVE, HEAD FILEOUT)."""
    a, b = _pair("ex-gwf-sfr-p01")
    got, want = getattr(a.get_model().oc, name).get_data(), getattr(b.get_model().oc, name)
    want = want.get_data()
    if name == "saverecord":
        got, want = got[0], want[0]
    assert_rows(got, want)


def test_flopy_output_control_rows_write_a_valid_file(scratch):
    a, _ = _pair("ex-gwf-sfr-p01")
    oc = a.get_model().oc
    oc.saverecord.set_data([("HEAD", "ALL"), ("BUDGET", "FREQUENCY", 2)], key=0)
    oc.head_filerecord.set_data([("heads.hds",)])
    path = _write(a, scratch, "ex-gwf-sfr-p01.oc")
    assert _section(path, "period 1") == [
        ["save", "head", "all"],
        ["save", "budget", "frequency", 2.0],
    ]
    assert ["head", "fileout", "heads.hds"] in _section(path, "options")


@pytest.mark.parametrize(
    "example, ftype",
    [("ex-gwf-maw-p01a", "maw"), ("ex-gwf-sfr-p01", "sfr"), ("ex-gwf-lak-p02", "lak")],
)
def test_keystring_period_rows_match_flopy(example, ftype):
    """A setting column is named mawsetting, then mawsetting_data, as in FloPy."""
    a, b = _pair(example)
    got = a.get_model().get_package(ftype).perioddata.get_data()
    want = b.get_model().get_package(ftype).perioddata.get_data()
    assert list(got) == list(want)
    for k in want:
        assert_rows(got[k], want[k])


def test_flopy_sfr_settings_write_the_file_rows(scratch):
    """DIVERSION names its diversion from one in the file, from zero in FloPy."""
    a, b = _pair("ex-gwf-sfr-p01")
    want = b.get_model().sfr.perioddata.get_data()[0].tolist()
    rows = [
        tuple(int(v) if isinstance(v, float) and v.is_integer() else v for v in r) for r in want
    ]
    a.get_model().sfr.perioddata.set_data({0: rows})
    name = "ex-gwf-sfr-p01.sfr"
    written = _section(_write(a, scratch, name), "period 1")
    assert written == _section(EXAMPLES / "ex-gwf-sfr-p01" / name, "period 1")


def test_assigning_a_variable_sets_its_data(scratch):
    """``npf.k = 42.0`` is FloPy's setter; it must reach the file, not hide the data."""
    a, _ = _pair("ex-gwf-sfr-p01")
    a.get_model().npf.k = 42.0
    assert isinstance(a.get_model().npf.k, flors._package.MFData)
    _write(a, scratch, "ex-gwf-sfr-p01.npf")
    k = flors.MFSimulation.load(sim_ws=scratch).get_model().npf.k.array
    assert np.all(k == 42.0)


def test_hyphenated_names_take_underscores_and_set_their_period(scratch):
    a, b = _pair("ex-gwf-sfr-p01")
    sto = a.get_model().sto
    assert sto.steady_state.name == "steady-state"
    assert sto.steady_state.get_data(0) is True
    assert b.get_model().sto.steady_state.get_data(0) is True
    sto.steady_state = {0: False}
    sto.transient = {0: True}
    path = _write(a, scratch, "ex-gwf-sfr-p01.sto")
    assert _section(path, "period 1") == [["transient"]]
    assert ["begin", "period"] not in [ln.split() for ln in path.read_text().lower().splitlines()]


@pytest.mark.parametrize("package, name", [("npf", "k"), ("dis", "botm")])
def test_one_value_per_layer_fills_each_layer(package, name):
    """FloPy's layered form: a list of nlay values gives each layer its own constant."""
    a, b = _pair("ex-gwf-twri01")
    values = [-1.0, -2.0, -3.0, -4.0, -5.0]
    got, want = (getattr(s.get_model().get_package(package), name) for s in (a, b))
    got.set_data(values)
    want.set_data(values)
    assert got.array.shape == (5, 15, 15)
    assert np.array_equal(got.array, want.array)


@pytest.mark.parametrize("package, name", [("wel", "stress_period_data"), ("sfr", "perioddata")])
def test_period_list_array_covers_every_period(package, name):
    """FloPy's ``.array``: a list over all periods, filled forward, None after an empty block."""
    a, b = _pair("ex-gwf-sfr-p01")
    got, want = (getattr(s.get_model().get_package(package), name).array for s in (a, b))
    assert isinstance(got, list) and len(got) == len(want) == 3
    for g, w in zip(got, want):
        assert (g is None) == (w is None)
        if w is not None:
            assert_rows(g, w)


@pytest.mark.parametrize("package, name", [("rcha_0", "recharge"), ("evta_0", "rate")])
def test_period_array_stacks_every_period(package, name):
    a, b = _pair("ex-gwf-sfr-p01")
    got, want = (getattr(s.get_model().get_package(package), name) for s in (a, b))
    assert got.array.shape == want.array.shape == (3, 1, 15, 10)
    assert np.array_equal(got.array, want.array)
    assert list(got.get_data()) == list(want.get_data())


def _names_of(found):
    if found is None or isinstance(found, list):
        return found if found is None else [p.package_name for p in found]
    return found.package_name


@pytest.mark.parametrize("example", ["ex-gwf-sfr-p01", "ex-gwf-advtidal"])
def test_get_package_finds_what_flopy_finds(example):
    """Name first, then type, file name and a name prefix: ``rch`` finds ``rcha_0``."""
    a, b = _pair(example)
    ma, mb = a.get_model(), b.get_model()
    queries = ["rch", "evt", "wel", "wel_0", "oc", "rch-zone_2", "rch-zone", f"{example}.dis"]
    for q in queries:
        assert _names_of(ma.get_package(q)) == _names_of(mb.get_package(q)), q
    assert _names_of(ma.get_package("rch", type_only=True)) == _names_of(
        mb.get_package("rch", type_only=True)
    )
    assert _names_of(ma.rch) == _names_of(mb.rch)


def test_flopy_multiplier_keywords_are_taken(scratch):
    """apply_mult and multiplier are FloPy keywords; flors folds FACTOR into the values."""
    a, _ = _pair("ex-gwf-twri01")
    m = a.get_model()
    m.npf.k.set_data(0.5, multiplier=2.0)
    assert np.all(m.npf.k.get_data(apply_mult=True) == 1.0)
    assert np.array_equal(m.npf.k.get_data(apply_mult=False), m.npf.k.array)
    assert len(m.wel.stress_period_data.get_data(0, apply_mult=True)) == 15
    _write(a, scratch, "ex-gwf-twri01.npf")
    sim = flopy.mf6.MFSimulation.load(sim_ws=scratch, verbosity_level=0)
    assert np.all(sim.get_model().npf.k.array == 1.0)
