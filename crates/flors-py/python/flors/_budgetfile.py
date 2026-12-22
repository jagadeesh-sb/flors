"""FloPy's ``CellBudgetFile`` on the flors reader: same method names, arguments and shapes."""

import warnings

import numpy as np

from . import _flors
from ._headfile import check_precision, record_index

HEADER_DTYPE = np.dtype(
    [
        ("kstp", "<i4"),
        ("kper", "<i4"),
        ("text", "S16"),
        ("ncol", "<i4"),
        ("nrow", "<i4"),
        ("nlay", "<i4"),
        ("imeth", "<i4"),
        ("delt", "<f8"),
        ("pertim", "<f8"),
        ("totim", "<f8"),
        ("modelnam", "S16"),
        ("paknam", "S16"),
        ("modelnam2", "S16"),
        ("paknam2", "S16"),
    ]
)


def _unique(values):
    out = []
    for v in values:
        if v not in out:
            out.append(v)
    return out


class CellBudgetFile:
    """A MODFLOW 6 budget file, as ``flopy.utils.CellBudgetFile``.

    Only double precision compact budgets are read, which is all MODFLOW 6 writes. Without a
    model grid, as in FloPy, list records spread over the grid take the (nlay, nrow, ncol)
    shape of the file's first array record.
    """

    def __init__(self, filename, precision="auto", verbose=False, **kwargs):
        check_precision(precision)
        if kwargs:
            raise ValueError(f"LayerFile error: unrecognized kwargs: {','.join(kwargs)}")
        self.filename = filename
        self.precision = "double"
        self.verbose = verbose
        self._f = _flors.CellBudgetFile(str(filename))
        self.nlay, self.nrow, self.ncol = self._f.shape
        self.shape = (self.nlay, self.nrow, self.ncol)
        self.nnodes = self.nlay * self.nrow * self.ncol
        # FloPy takes these from its header record array, so they are numpy scalars.
        self.times = [np.float64(t) for t in self._f.times()]
        self.kstpkper = [(np.int32(s + 1), np.int32(p + 1)) for s, p in self._f.kstpkper()]
        self._recordarray = None

    @property
    def recordarray(self):
        """Every header as FloPy's record array, names padded as MODFLOW 6 wrote them."""
        if self._recordarray is None:
            texts = _flors.budget_texts(str(self.filename))
            rows = []
            for i, f, t in zip(self._f.header_ints(), self._f.header_floats(), texts):
                rows.append((i[0], i[1], t[0], *i[2:], *f, *t[1:]))
            self._recordarray = np.array(rows, dtype=HEADER_DTYPE)
        return self._recordarray

    @property
    def textlist(self):
        """Distinct 16-byte record names, in order of first appearance."""
        # Iterating the column (not tolist) keeps numpy.bytes_ items, as FloPy's lists hold.
        return _unique(list(self.recordarray["text"]))

    @property
    def imethlist(self):
        """The imeth of each distinct record name."""
        ra = self.recordarray
        return [ra["imeth"][ra["text"] == t][0] for t in self.textlist]

    @property
    def paknamlist_from(self):
        """Distinct 16-byte ``paknam`` values."""
        return _unique(list(self.recordarray["paknam"]))

    @property
    def paknamlist_to(self):
        """Distinct 16-byte ``paknam2`` values."""
        return _unique(list(self.recordarray["paknam2"]))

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
        """Distinct zero-based (kstp, kper)."""
        return [(s - 1, p - 1) for s, p in self.kstpkper]

    def get_unique_record_names(self, decode=False):
        """Distinct record names, 16 characters with MODFLOW 6's padding."""
        return [t.decode() for t in self.textlist] if decode else self.textlist

    def get_unique_package_names(self, decode=False, to=False):
        """Distinct package names (``paknam2`` when ``to``), padded to 16 characters."""
        names = self.paknamlist_to if to else self.paknamlist_from
        return [t.decode() for t in names] if decode else names

    def list_records(self):
        """Print every header, as FloPy's deprecated ``list_records``."""
        warnings.warn("list_records() is deprecated; use headers instead.", DeprecationWarning)
        for rec in self.recordarray:
            print(rec)

    def get_indices(self, text=None):
        """Record numbers holding ``text`` (matched as FloPy does), or None without text."""
        if text is None:
            return None
        text = text.decode() if isinstance(text, bytes) else text
        return np.array(self._f.indices(text=text), dtype=np.int64)

    def get_data(
        self,
        idx=None,
        kstpkper=None,
        totim=None,
        text=None,
        paknam=None,
        paknam2=None,
        full3D=False,
        variable="q",
    ):
        """Every record matching all given filters, as arrays or record arrays."""
        if totim is not None and len(self.times) == 0:
            raise ValueError("This budget file has no times; use kstpkper or idx.")
        filters = {
            "kstpkper": None if kstpkper is None else (int(kstpkper[0]), int(kstpkper[1])),
            "totim": None if totim is None else float(totim),
            "text": text.decode() if isinstance(text, bytes) else text,
            "paknam": paknam.decode() if isinstance(paknam, bytes) else paknam,
            "paknam2": paknam2.decode() if isinstance(paknam2, bytes) else paknam2,
        }
        if idx is None and all(v is None for v in filters.values()):
            raise TypeError(
                "get_data() missing 1 required argument: 'kstpkper', 'totim', 'idx', or 'text'"
            )
        if variable != "q" and not full3D:
            raise ValueError("'variable' is only used when full3D=True.")
        n = len(self)
        if idx is None or np.isscalar(idx):
            picked = self._f.indices(idx=None if idx is None else record_index(idx, n), **filters)
        else:
            wanted = {record_index(i, n) for i in np.atleast_1d(idx)}
            if any(v is not None for v in filters.values()):
                picked = [i for i in self._f.indices(**filters) if i in wanted]
            else:
                picked = sorted(wanted)
        return [self.get_record(i, full3D=full3D, variable=variable) for i in picked]

    def get_record(self, idx, full3D=False, variable="q"):
        """Record ``idx``: an (nlay, nrow, ncol) array, a record array of list entries, or
        with ``full3D`` a masked array over the grid."""
        idx = record_index(np.atleast_1d(idx)[0], len(self))
        rec = self._f.record(idx)
        if isinstance(rec, np.ndarray):
            return rec
        if full3D:
            data, mask = self._f.full3d(idx, variable)
            return np.ma.MaskedArray(data, mask=mask).reshape(self.shape)
        aux_names, node, node2, q, aux = rec
        fields = [("node", "<i4"), ("node2", "<i4"), ("q", "<f8")]
        fields += [(n, "<f8") for n in aux_names]
        out = np.empty(len(q), dtype=fields)
        out["node"], out["node2"], out["q"] = node, node2, q
        for name, col in zip(aux_names, aux):
            out[name] = col
        return out.view(np.recarray)

    def get_ts(self, idx, text=None, times=None, variable="q"):
        """Time series of one term at zero-based (layer, row, col) cells:
        (number of (kstp, kper), ncells + 1), time first."""
        if text is None:
            raise ValueError("text keyword must be provided to CellBudgetFile get_ts() method.")
        if variable != "q":
            raise ValueError(
                "A modelgrid instance must be provided during "
                "instantiation to get IMETH=6 timeseries data"
            )
        cells = [idx] if isinstance(idx, tuple) else idx
        if not isinstance(cells, list):
            raise TypeError(f"Invalid index type, expected int, tuple or list, got {type(idx)}")
        for c in cells:
            if not isinstance(c, (list, tuple)) or len(c) != 3:
                raise ValueError(f"Expected DIS cell index (layer, row, col), got: {c}")
        self._check_record_shape(text, cells)
        return self._f.ts(text, [tuple(int(v) for v in c) for c in cells])

    def _check_record_shape(self, text, cells):
        """FloPy indexes each record in the shape its header gives, so a cell outside that
        shape (FLOW-JA-FACE is (1, 1, nja)) raises IndexError; flors raises it too."""
        ra = self.recordarray
        hits = np.nonzero(np.char.find(ra["text"], text.upper().encode()) >= 0)[0]
        if len(hits) == 0:
            return
        r = ra[hits[0]]
        shape = (abs(int(r["nlay"])), int(r["nrow"]), int(r["ncol"]))
        for c in cells:
            for v, n in zip(c, shape):
                if v >= n:
                    raise IndexError(f"index {v} is out of bounds for axis 0 with size {n}")
