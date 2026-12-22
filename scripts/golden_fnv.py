"""64-bit FNV-1a, as in crates/flors/tests/golden/harness/fnv.rs: byte-wise over
files and cache keys, word-wise over decoded values (floats as IEEE 754 bits with
NaN made canonical, integers as int64), the form of scripts/fixtures_readers.py.
numba compiles the loop; the pure Python fallback gives the same hash, slowly.
"""

from __future__ import annotations

import os
from pathlib import Path

import numpy as np

BASIS = 0xCBF29CE484222325
PRIME = 0x100000001B3
MASK = (1 << 64) - 1
QNAN = 0x7FF8000000000000

try:
    from numba import njit

    @njit(cache=True)
    def _fold(h, words):  # pragma: no cover - compiled
        p = np.uint64(PRIME)
        for w in words:
            h = (h ^ w) * p
        return h

    HAVE_NUMBA = True
except ImportError:  # pragma: no cover - only without numba
    HAVE_NUMBA = False

    def _fold(h, words):
        h = int(h)
        for w in words.tolist():
            h = ((h ^ int(w)) * PRIME) & MASK
        return np.uint64(h)


def fold(h: int, words: np.ndarray) -> int:
    """Continue hash `h` over `words` (any unsigned integer array)."""
    if words.size == 0:
        return h
    return int(_fold(np.uint64(h), np.ascontiguousarray(words, dtype=np.uint64)))


def float_words(a) -> np.ndarray:
    """IEEE 754 bits of `a` as float64, NaN made canonical."""
    x = np.ascontiguousarray(np.asarray(a, dtype=np.float64).ravel())
    w = x.view(np.uint64).copy()
    w[np.isnan(x)] = QNAN
    return w


def int_words(a) -> np.ndarray:
    """Two's complement bits of `a` as int64."""
    return np.ascontiguousarray(np.asarray(a).ravel().astype(np.int64)).view(np.uint64)


def hex64(h: int) -> str:
    """The hash as 16 lowercase hex digits, the form stored in JSON."""
    return f"{h:016x}"


def hash_floats(a) -> str:
    """Word-wise hash of float values."""
    return hex64(fold(BASIS, float_words(a)))


def hash_bytes(data: bytes, h: int = BASIS) -> int:
    """Continue byte-wise hash `h` over `data`."""
    return fold(h, np.frombuffer(data, dtype=np.uint8))


def hash_file(path: Path) -> str:
    """Byte-wise hash of a whole file, read in chunks so large files fit in memory."""
    h = BASIS
    with open(path, "rb") as f:
        while chunk := f.read(1 << 26):
            h = hash_bytes(chunk, h)
    return hex64(h)


def input_files(root: Path) -> list[str]:
    """Every file under `root`, as sorted forward-slash relative paths."""
    out = []
    for d, _, files in os.walk(root):
        for f in files:
            out.append((Path(d) / f).relative_to(root).as_posix())
    return sorted(out)


def tree_key(root: Path) -> str:
    """Cache key of a folder: for each file in sorted order, the path, a zero byte, the
    length as 8 little-endian bytes, then the bytes. Matches `tree_key` in the Rust test."""
    h = BASIS
    for rel in input_files(root):
        data = (root / rel).read_bytes()
        h = hash_bytes(rel.encode() + b"\0" + len(data).to_bytes(8, "little"), h)
        h = hash_bytes(data, h)
    return hex64(h)


def self_check() -> None:
    """Known FNV-1a 64 values, so a broken compile cannot pass unnoticed."""
    assert hex64(hash_bytes(b"")) == "cbf29ce484222325"
    assert hex64(hash_bytes(b"hello")) == "a430d84680aabd0b"
    h = BASIS
    for w in [1, 2**63, 5]:
        h = ((h ^ w) * PRIME) & MASK
    assert fold(BASIS, np.array([1, 2**63, 5], dtype=np.uint64)) == h
