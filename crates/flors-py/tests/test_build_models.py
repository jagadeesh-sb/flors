"""Models built from nothing with flors against the same scripts run with FloPy 3.12.0:
every input value equal (FloPy's loader on both folders), and every MODFLOW 6 output file
equal byte for byte. The planted faults are in test_build_check.py and below."""

import pytest
import test_build_cases as c1
import test_build_cases2 as c2
from conftest import assert_same_file
from test_build_check import build_pair, compare_inputs, compare_outputs

CASES = {
    "tutorial01": c1.tutorial01,
    "data01": c1.data01,
    "data02": c1.data02,
    "data03": c1.data03,
    "gwt": c2.gwt,
    "disv": c2.disv,
    "gwe": c2.gwe,
    "forms": c2.forms,
    "exg": c2.exg,
    "children": c2.children,
}
# The documentation does not run these two, and MODFLOW 6.8.2 refuses both, for FloPy's
# files and for flors': their model names are longer than the 16 characters it allows.
NOT_RUN = {"data02", "data03"}


@pytest.mark.parametrize("case", list(CASES))
def test_inputs_match_flopy(case, scratch):
    ws_a, ws_b = build_pair(CASES[case], scratch)
    assert compare_inputs(ws_a, ws_b) > 0


@pytest.mark.parametrize("case", [k for k in CASES if k not in NOT_RUN])
def test_outputs_match_flopy(case, scratch):
    ws_a, ws_b = build_pair(CASES[case], scratch)
    files, heads, budgets = compare_outputs(ws_a, ws_b)
    assert files >= 2 and heads + budgets > 0


@pytest.mark.parametrize("case", list(CASES))
def test_planted_fault_is_caught(case, scratch):
    """One value changed by one part in 2**40 in the flors build: the input comparison
    must see it, and so must the output comparison where MODFLOW 6 runs."""
    ws_a, ws_b = build_pair(CASES[case], scratch, fault=1.0 + 2.0**-40)
    with pytest.raises(AssertionError, match="differ"):
        compare_inputs(ws_a, ws_b)
    if case not in NOT_RUN:
        with pytest.raises(AssertionError):
            compare_outputs(ws_a, ws_b)


def test_file_difference_message_is_short(tmp_path):
    """Two 2 MB files one byte apart: the failure names the byte and stays one short line,
    instead of a pytest diff of the whole files (which hung CI)."""
    a, b = tmp_path / "a.hds", tmp_path / "b.hds"
    data = bytes(range(256)) * 8192
    a.write_bytes(data)
    b.write_bytes(data[:1000] + b"\xff" + data[1001:])
    with pytest.raises(AssertionError, match="first at 1000") as err:
        assert_same_file(a, b)
    assert len(str(err.value)) < 120
    assert_same_file(a, a)
