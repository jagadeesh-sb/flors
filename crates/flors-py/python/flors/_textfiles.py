"""FloPy's ``Mf6ListBudget`` and ``Mf6Obs`` on the flors readers."""

import os

import numpy as np

from . import _flors

VOLUME_KEY = "VOLUME BUDGET FOR ENTIRE MODEL"


class Mf6ListBudget:
    """Budget tables of a MODFLOW 6 listing file, as ``flopy.utils.Mf6ListBudget``.

    Values are float32, as FloPy stores them. Times come from the DAYS column; other
    ``timeunit`` values are not built yet. FloPy leaves the ``tslen`` column of the
    cumulative array unset (memory garbage); flors fills it with the step lengths.
    """

    def __init__(self, file_name, budgetkey=None, timeunit="days"):
        assert os.path.exists(file_name), f"file_name {file_name} not found"
        if timeunit.upper() != "DAYS":
            raise NotImplementedError("flors reads listing-file times in days only")
        self.file_name = file_name
        self.budgetkey = budgetkey or VOLUME_KEY
        lb = _flors.ListBudget(str(file_name), self.budgetkey)
        self.entries = lb.entries
        self._isvalid = len(lb.kstpkper) > 0
        dtype = np.dtype(
            [("totim", np.float32), ("time_step", np.int32), ("stress_period", np.int32)]
            + [(e, np.float32) for e in self.entries]
            + [("tslen", np.float32)]
        )
        n = len(lb.kstpkper)
        self.inc = np.recarray(shape=(n,), dtype=dtype)
        self.cum = np.recarray(shape=(n,), dtype=dtype)
        steps = np.array(lb.kstpkper, dtype=np.int32).reshape(n, 2)
        for arr, vals in ((self.inc, lb.inc()), (self.cum, lb.cum())):
            for i, e in enumerate(self.entries):
                arr[e] = vals[:, i]
            arr["totim"] = lb.totim
            arr["tslen"] = lb.tslen
            arr["time_step"] = steps[:, 0]
            arr["stress_period"] = steps[:, 1]

    def isvalid(self):
        """True when at least one budget table was found."""
        return self._isvalid

    def get_record_names(self):
        """Column names of the budget record arrays."""
        return self.inc.dtype.names if self._isvalid else None

    def get_times(self):
        """Total time of each budget."""
        return self.inc["totim"].tolist() if self._isvalid else None

    def get_tslens(self):
        """Time step length of each budget."""
        return self.inc["tslen"].tolist() if self._isvalid else None

    def get_kstpkper(self):
        """Zero-based (kstp, kper) of each budget."""
        if not self._isvalid:
            return None
        return list(zip(self.inc["time_step"], self.inc["stress_period"]))

    def _select(self, arr, names):
        if names is None:
            return arr
        names = ["totim", "time_step", "stress_period"] + (
            names if isinstance(names, list) else [names]
        )
        return np.array(arr)[names].view(np.recarray)

    def get_incremental(self, names=None):
        """Rates per budget, optionally only some columns."""
        return self._select(self.inc, names) if self._isvalid else None

    def get_cumulative(self, names=None):
        """Cumulative amounts per budget, optionally only some columns."""
        return self._select(self.cum, names) if self._isvalid else None

    def get_budget(self, names=None):
        """(incremental, cumulative) record arrays."""
        if not self._isvalid:
            return None
        return self._select(self.inc, names), self._select(self.cum, names)

    def get_data(self, kstpkper=None, idx=None, totim=None, incremental=False):
        """One budget as (index, value, name) rows; outflows negative, as FloPy."""
        if not self._isvalid:
            return None
        if kstpkper is not None:
            keys = [(int(a), int(b)) for a, b in self.get_kstpkper()]
            ipos = keys.index(tuple(kstpkper)) if tuple(kstpkper) in keys else None
        elif totim is not None:
            times = self.get_times()
            ipos = times.index(totim) if totim in times else None
        else:
            ipos = -1 if idx is None else idx
        if ipos is None:
            return None
        t = (self.inc if incremental else self.cum)[ipos]
        dtype = np.dtype([("index", np.int32), ("value", np.float32), ("name", "|S25")])
        names = self.inc.dtype.names[3:]
        v = np.recarray(shape=(len(names),), dtype=dtype)
        for i, name in enumerate(names):
            v[i]["index"] = i
            v[i]["value"] = (-1.0 if "_OUT" in name else 1.0) * t[name]
            v[i]["name"] = name
        return v


def _obs_dtype(columns):
    ints = {"KPER", "KSTP", "NULL"}
    return np.dtype([(c, int if c in ints else "f8") for c in columns])


class Mf6Obs:
    """MODFLOW 6 observation output, CSV or binary, as ``flopy.utils.Mf6Obs``.

    ``isBinary="auto"`` tells the two apart by the file's first bytes. FloPy's automatic
    check always picks CSV, so FloPy needs ``isBinary=True`` for binary files.
    """

    def __init__(self, filename, verbose=False, isBinary="auto"):
        self.verbose = verbose
        binary = None if isBinary == "auto" else bool(isBinary)
        o = _flors.ObsFile(str(filename), binary)
        cols, vals = o.columns, o.data()
        self.data = np.empty(vals.shape[0], dtype=_obs_dtype(cols)).view(np.recarray)
        for i, c in enumerate(cols):
            self.data[c] = vals[:, i]
        self.obsnames = [c for c in cols if c.lower() != "totim"]
        if binary is None:
            with open(filename, "rb") as f:
                binary = b"\x00" in f.read(100)
        # FloPy reads NOBS from a binary file's header (int32) and counts CSV columns.
        self.nobs = np.int32(len(self.obsnames)) if binary else len(self.obsnames)

    def get_times(self):
        """Simulation time of every row."""
        return self.data["totim"].reshape(self.get_ntimes()).tolist()

    def get_ntimes(self):
        """Number of rows."""
        return self.data["totim"].shape[0]

    def get_nobs(self):
        """Number of observations."""
        return self.nobs

    def get_obsnames(self):
        """Observation names, ``totim`` left out."""
        return list(self.data.dtype.names[1:])

    def get_data(self, idx=None, obsname=None, totim=None):
        """Rows (all, one by ``idx`` or one by ``totim``) of all or one observation,
        with ``totim`` always first."""
        i0, i1 = 0, self.data.shape[0]
        if totim is not None:
            i0 = int(np.asarray(self.data["totim"] == totim).nonzero()[0][0])
            i1 = i0 + 1
        elif idx is not None:
            i0 = idx if idx < i1 else 0
            i1 = i0 + 1
        if obsname is None:
            names = self.get_obsnames()
        elif obsname not in self.data.dtype.names:
            return None
        else:
            names = obsname if isinstance(obsname, list) else [obsname]
        names = ["totim"] + list(names)
        dtype2 = np.dtype({n: self.data.dtype.fields[n] for n in names})
        sel = np.ndarray(self.data.shape, dtype2, self.data, 0, self.data.strides)
        return sel[i0:i1]


class CsvFile:
    """A MODFLOW 6 CSV output file (budget CSV, solver CSV), as FloPy's ``CsvFile``."""

    def __init__(self, csvfile, delimiter=","):
        if delimiter != ",":
            raise NotImplementedError("flors reads comma-separated files only")
        o = _flors.ObsFile(str(csvfile), False)
        cols, vals = o.columns, o.data()
        self._header = cols
        self.data = np.empty(vals.shape[0], dtype=_obs_dtype(cols)).view(np.recarray)
        for i, c in enumerate(cols):
            self.data[c] = vals[:, i]

    @property
    def obsnames(self):
        """Column names other than ``totim``."""
        return [c for c in self._header if c.lower() != "totim"]

    @property
    def nobs(self):
        """Number of columns other than ``totim``."""
        return len(self.obsnames)
