"""Smoke test for an installed flors wheel: import it, write a small head file laid out as
MODFLOW 6 writes it, read it back with flors.utils.HeadFile and require the values written.

The CI wheels job runs this on every wheel it builds, once as written and once per planted
fault (--plant KIND), which changes the file or the expected version after the expected
values are fixed; each planted run must report its change, so a check that cannot fail is
found out. --flopy also reads the file with FloPy 3.12.0 and requires the same results.

Run it from outside the repository, so `import flors` finds the installed wheel.

Usage: python scripts/smoke_wheel.py [--plant value|time|step|shape|version] [--flopy]
Exit status: 0 when the check passes, or with --plant when the planted fault is caught.
"""

import argparse
import importlib.metadata
import struct
import sys
import tempfile
from pathlib import Path

import numpy as np

SHAPE = (2, 2, 3)
TIMES = [(1, 1, 1.0), (2, 1, 2.5)]
# Each planted fault and the start of the problem text that must report it.
PLANTS = {
    "value": "totim 2.5: 1 values differ",
    "time": "times ",
    "step": "kstpkper ",
    "shape": "totim 1.0: shape ",
    "version": "flors.__version__ ",
}


def expected_heads():
    """Two times of a (2, 2, 3) head array; every value differs from every other."""
    base = np.arange(np.prod(SHAPE), dtype=np.float64).reshape(SHAPE)
    return [base * 0.5 + 10.0 * t for t in range(len(TIMES))]


def head_bytes(arrays, times, shape):
    """MODFLOW 6's layout: per layer kstp, kper, pertim, totim, 16-character text, ncol,
    nrow, ilay, then the layer's values, little-endian, with no record markers."""
    nlay, nrow, ncol = shape
    out = bytearray()
    for (kstp, kper, totim), arr in zip(times, arrays):
        for lay in range(nlay):
            out += struct.pack("<2i2d", kstp, kper, totim, totim)
            out += f"{'HEAD':>16}".encode()
            out += struct.pack("<3i", ncol, nrow, lay + 1)
            out += arr[lay].astype("<f8").tobytes()
    return bytes(out)


def read_with(module, path):
    """(times, kstpkper, data at each time) as the module's HeadFile reads them."""
    hf = module.utils.HeadFile(str(path))
    times = [float(t) for t in hf.get_times()]
    steps = [(int(s), int(p)) for s, p in hf.get_kstpkper()]
    return times, steps, [np.asarray(hf.get_data(totim=t)) for t in times]


def problems_in(read, arrays):
    """Every way the reading differs from what was written, as text."""
    times, steps, data = read
    found = []
    want_times = [t for _, _, t in TIMES]
    want_steps = [(s - 1, p - 1) for s, p, _ in TIMES]
    if times != want_times:
        found.append(f"times {times}, want {want_times}")
    if steps != want_steps:
        found.append(f"kstpkper {steps}, want {want_steps}")
    for t, got, want in zip(times, data, arrays):
        if got.shape != want.shape or got.dtype != np.float64:
            found.append(
                f"totim {t}: shape {got.shape} {got.dtype}, want {want.shape} float64"
            )
        elif got.tobytes() != want.tobytes():
            found.append(f"totim {t}: {int((got != want).sum())} values differ")
    return found


def version_problems(version):
    installed = importlib.metadata.version("flors")
    if version != installed:
        return [f"flors.__version__ {version}, installed metadata {installed}"]
    return []


def planted_file(kind, arrays):
    """The bytes to write and the version to check, with the fault `kind` planted."""
    written, times, shape = [a.copy() for a in arrays], list(TIMES), SHAPE
    if kind == "value":
        written[1][1, 0, 2] += 1.0
    elif kind == "time":
        times[1] = (2, 1, 3.0)
    elif kind == "step":
        times[1] = (3, 1, 2.5)
    elif kind == "shape":
        # The same values, with NROW and NCOL swapped in every header.
        shape = (SHAPE[0], SHAPE[2], SHAPE[1])
        written = [a.reshape(shape) for a in written]
    return head_bytes(written, times, shape)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--plant", choices=sorted(PLANTS), help="plant one fault")
    parser.add_argument("--flopy", action="store_true", help="also compare with FloPy")
    args = parser.parse_args()

    import flors

    print(f"flors {flors.__version__} from {Path(flors.__file__).parent}")
    print(f"Python {sys.version.split()[0]}, numpy {np.__version__}")
    arrays = expected_heads()
    version = flors.__version__ + (".planted" if args.plant == "version" else "")
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "smoke.hds"
        path.write_bytes(planted_file(args.plant, arrays))
        found = version_problems(version) + problems_in(read_with(flors, path), arrays)
        if args.flopy:
            import flopy

            print(f"FloPy {flopy.__version__}")
            found += [
                f"FloPy: {p}" for p in problems_in(read_with(flopy, path), arrays)
            ]
    for p in found:
        print(f"  {p}")
    if args.plant:
        caught = any(p.startswith(PLANTS[args.plant]) for p in found)
        print(f"planted {args.plant} fault {'caught' if caught else 'NOT caught'}")
        return 0 if caught else 1
    print(
        "smoke test passed"
        if not found
        else f"smoke test failed: {len(found)} problems"
    )
    return 0 if not found else 1


if __name__ == "__main__":
    sys.exit(main())
