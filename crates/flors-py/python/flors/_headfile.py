"""FloPy's ``HeadFile`` on the flors reader: same method names, arguments and shapes."""

import warnings

import numpy as np

from . import _flors

HEADER_DTYPE = np.dtype(
    [
        ("kstp", "<i4"),
        ("kper", "<i4"),
        ("pertim", "<f8"),
        ("totim", "<f8"),
        ("text", "S16"),
        ("ncol", "<i4"),
        ("nrow", "<i4"),
        ("ilay", "<i4"),
    ]
)


class MissingTextError(ValueError, EOFError):
    """No record carries the asked-for text. FloPy reads to the end of the file and raises
    EOFError there, so this is an EOFError too and FloPy's handlers still catch it."""


class NotAHeadFileError(ValueError, EOFError):
    """The file holds no head records. FloPy reads such a file to its end and raises
    EOFError (ValueError when it cannot tell the precision), so this is both."""


def record_index(idx, n):
    """A record number as FloPy takes it, through numpy: a negative one counts from the
    end, and one out of range raises numpy's IndexError."""
    i = int(idx)
    if not -n <= i < n:
        raise IndexError(f"index {i} is out of bounds for axis 0 with size {n}")
    return i + n if i < 0 else i


def check_precision(precision):
    """MODFLOW 6 writes only double precision, so that is all flors reads."""
    if precision not in ("auto", "double"):
        raise ValueError(f"flors reads double precision files only, not {precision!r}")


class HeadFile:
    """A MODFLOW 6 head, concentration or temperature file, as ``flopy.utils.HeadFile``;
    ``text`` must name a label the file holds, as in FloPy."""

    def __init__(self, filename, text="head", precision="auto", verbose=False, **kwargs):
        check_precision(precision)
        if kwargs:
            raise ValueError(f"LayerFile error: unrecognized kwargs: {','.join(kwargs)}")
        self.filename = filename
        self.text = text.encode()
        self.precision = "double"
        self.verbose = verbose
        try:
            self._f = _flors.HeadFile(str(filename))
        except ValueError as e:
            raise NotAHeadFileError(f"{filename} is not a head file: {e}") from e
        if not any(text.upper() in r[4] for r in self._f.headers()):
            raise MissingTextError(f"no record with text {text!r} in {filename}")
        self._recordarray = None
        self.nlay, self.nrow, self.ncol = self._f.nlay, self._f.nrow, self._f.ncol
        # FloPy takes these from its header record array, so they are numpy scalars.
        self.times = [np.float64(t) for t in self._f.times()]
        self.kstpkper = [(np.int32(s + 1), np.int32(p + 1)) for s, p in self._f.kstpkper()]

    @property
    def recordarray(self):
        """Every header as FloPy's record array, text padded as MODFLOW 6 wrote it."""
        if self._recordarray is None:
            texts = _flors.head_texts(str(self.filename))
            rows = [(*r[:4], t, *r[5:]) for r, t in zip(self._f.headers(), texts)]
            self._recordarray = np.array(rows, dtype=HEADER_DTYPE)
        return self._recordarray

    def __len__(self):
        return len(self._f)

    def get_nrecords(self):
        """Number of records, as FloPy's deprecated ``get_nrecords``."""
        warnings.warn("get_nrecords is deprecated; use len(obj) instead.", DeprecationWarning)
        return len(self)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def close(self):
        """Nothing to close: the file was read into memory when opened."""

    def get_times(self):
        """Distinct simulation times in the file."""
        return list(self.times)

    def get_kstpkper(self):
        """Distinct zero-based (kstp, kper), one per time."""
        return [(s - 1, p - 1) for s, p in self.kstpkper]

    def list_records(self):
        """Print every header, as FloPy's deprecated ``list_records``."""
        warnings.warn("list_records() is deprecated; use headers instead.", DeprecationWarning)
        for header in self.recordarray:
            print(header)

    def get_data(self, kstpkper=None, idx=None, totim=None, mflay=None):
        """The (nlay, nrow, ncol) array (layer ``mflay`` alone if given); the last time by default."""
        if kstpkper is not None:
            data = self._f.data_kstpkper(int(kstpkper[0]), int(kstpkper[1]))
        elif totim is not None:
            data = self._f.data_totim(float(totim))
        elif idx is not None:
            data = self._f.data_idx(record_index(idx, len(self)))
        else:
            data = self._f.data_last()
        return data if mflay is None else data[mflay, :, :]

    def get_alldata(self, mflay=None, nodata=-9999):
        """Every time's array, (ntimes, nlay, nrow, ncol); ``nodata`` becomes NaN."""
        data = self._f.alldata(float(nodata))
        return data if mflay is None else data[:, mflay, :, :]

    def get_ts(self, idx):
        """Time series at zero-based (layer, row, col) cells: (ntimes, ncells + 1)."""
        cells = [idx] if isinstance(idx, tuple) else idx
        if not isinstance(cells, list):
            # FloPy raises ValueError here, and scripts catch that type.
            raise ValueError(f"Could not build kijlist from {idx}")  # noqa: TRY004
        for c in cells:
            if not isinstance(c, tuple) or len(c) != 3:
                raise ValueError(
                    f"DIS structured grid requires 3-tuple (layer, row, col), got: {c}"
                )
            # FloPy checks the range in Python; a negative index must not reach Rust.
            for what, v, n in zip(
                ("Layer", "Row", "Column"), c, (self.nlay, self.nrow, self.ncol)
            ):
                if not 0 <= v < n:
                    raise ValueError(f"{what} index {v} out of range [0, {n})")
        return self._f.ts([tuple(int(v) for v in c) for c in cells])


class UcnFile(HeadFile):
    """A concentration file: ``HeadFile`` with FloPy's ``UcnFile`` default text."""

    def __init__(self, filename, text="concentration", precision="auto", verbose=False, **kw):
        super().__init__(filename, text=text, precision=precision, verbose=verbose, **kw)
