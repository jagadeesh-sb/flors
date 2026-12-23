"""Checks a release needs that no build step makes: the licence copies that go into the
crate and the wheel equal the repository's and are named in the package lists, and a
release tag names the version in Cargo.toml and CITATION.cff.

cargo and maturin can only package files inside the crate folder, so crates/flors and
crates/flors-py keep copies of LICENSE, NOTICE and the JTS licence text that NOTICE points
to; this check stops them drifting apart or dropping out of the include list and
license-files.

--self-test copies the files into a temporary folder, plants one fault at a time (a changed
byte in a copy, a missing copy, a file left out of either package list, a wrong tag, a
different CITATION.cff version) and requires each to be reported, so a check that cannot
fail is found out.

Usage: python scripts/release_check.py [--tag vX.Y.Z] [--self-test]
"""

import argparse
import re
import shutil
import sys
import tempfile
from pathlib import Path

import tomllib

ROOT = Path(__file__).resolve().parents[1]
COPIES = ["crates/flors", "crates/flors-py"]
# NOTICE names licenses/JTS-EDL-1.0.txt; EDL-1.0 asks binaries to carry its text.
LEGAL = ["LICENSE", "NOTICE", "licenses/JTS-EDL-1.0.txt"]
CRATE_TOML = "crates/flors/Cargo.toml"
PYPROJECT = "crates/flors-py/pyproject.toml"


def copy_problems(root):
    found = []
    for folder in COPIES:
        for name in LEGAL:
            copy = root / folder / name
            if not copy.is_file():
                found.append(f"{folder}/{name} is missing")
            elif copy.read_bytes() != (root / name).read_bytes():
                found.append(f"{folder}/{name} differs from {name}")
    return found


def list_problems(root):
    crate = tomllib.loads((root / CRATE_TOML).read_text(encoding="utf-8"))
    wheel = tomllib.loads((root / PYPROJECT).read_text(encoding="utf-8"))
    crate_list = crate["package"].get("include", [])
    wheel_list = wheel["project"].get("license-files", [])
    found = [
        f"{CRATE_TOML} include lacks /{n}" for n in LEGAL if f"/{n}" not in crate_list
    ]
    found += [
        f"{PYPROJECT} license-files lacks {n}" for n in LEGAL if n not in wheel_list
    ]
    return found


def versions(root):
    cargo = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    cff = re.search(
        r"^version:\s*(\S+)",
        (root / "CITATION.cff").read_text(encoding="utf-8"),
        re.MULTILINE,
    )
    return cargo["workspace"]["package"]["version"], cff.group(1) if cff else None


def tag_problems(root, tag):
    cargo, cff = versions(root)
    found = []
    if cff != cargo:
        found.append(f"CITATION.cff version {cff}, Cargo.toml version {cargo}")
    if tag is not None and tag != f"v{cargo}":
        found.append(f"tag {tag}, Cargo.toml version {cargo} (want v{cargo})")
    return found


def problems(root, tag):
    return copy_problems(root) + list_problems(root) + tag_problems(root, tag)


def scratch_copy(dest):
    names = [*LEGAL, "Cargo.toml", "CITATION.cff", CRATE_TOML, PYPROJECT]
    names += [f"{folder}/{name}" for folder in COPIES for name in LEGAL]
    for name in names:
        (dest / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / name, dest / name)


def drop_text(path, text):
    """Remove `text`, which must be there, so a plant that misses fails loudly."""
    content = path.read_text(encoding="utf-8")
    assert text in content, f"{text} not in {path}"
    path.write_text(content.replace(text, "", 1), encoding="utf-8")


def flip_byte(path):
    data = bytearray(path.read_bytes())
    data[len(data) // 2] ^= 1
    path.write_bytes(bytes(data))


def bump_cff(path):
    text = path.read_text(encoding="utf-8")
    path.write_text(
        re.sub(r"^version:.*$", "version: 99.0.0", text, flags=re.MULTILINE),
        encoding="utf-8",
    )


def self_test():
    """Each planted fault must be reported; the unplanted copy must pass."""
    cargo, _ = versions(ROOT)
    plants = [
        ("nothing planted", None, f"v{cargo}", None),
        (
            "changed byte",
            lambda r: flip_byte(r / "crates/flors/NOTICE"),
            None,
            "differs",
        ),
        (
            "missing copy",
            lambda r: (r / "crates/flors-py/LICENSE").unlink(),
            None,
            "missing",
        ),
        (
            "JTS text missing",
            lambda r: (r / "crates/flors/licenses/JTS-EDL-1.0.txt").unlink(),
            None,
            "JTS-EDL-1.0.txt is missing",
        ),
        (
            "crate include list",
            lambda r: drop_text(r / CRATE_TOML, '"/licenses/JTS-EDL-1.0.txt",'),
            None,
            "include lacks /licenses/JTS-EDL-1.0.txt",
        ),
        (
            "wheel license-files",
            lambda r: drop_text(r / PYPROJECT, ', "licenses/JTS-EDL-1.0.txt"'),
            None,
            "license-files lacks licenses/JTS-EDL-1.0.txt",
        ),
        ("wrong tag", None, "v9.9.9", "tag v9.9.9"),
        (
            "CITATION.cff version",
            lambda r: bump_cff(r / "CITATION.cff"),
            None,
            "CITATION",
        ),
    ]
    failed = 0
    for label, plant, tag, want in plants:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            scratch_copy(root)
            if plant:
                plant(root)
            found = problems(root, tag)
        ok = not found if want is None else any(want in p for p in found)
        failed += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {label}: {found or 'no problems'}")
    return failed


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--tag", help="the release tag, for example v0.1.0")
    parser.add_argument(
        "--self-test", action="store_true", help="plant faults and check"
    )
    args = parser.parse_args()
    if args.self_test:
        failed = self_test()
        print(f"self-test: {failed} planted faults not caught")
        return 1 if failed else 0
    found = problems(ROOT, args.tag)
    for p in found:
        print(p)
    print("release files agree" if not found else f"{len(found)} problems")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
