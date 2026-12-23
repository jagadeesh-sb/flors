"""FloPy's package and data views (``model.npf.k.array``) over the flors simulation."""

import numpy as np

# Members the definition files mark numeric_index: MODFLOW numbers them from one, FloPy from
# zero, so they shift on the way in and out. Cell ids are already zero-based in flors.
_ONE_BASED_WORDS = (
    "bndno cellidm cellidm1 cellidm2 cellidn cellidsj ic icell1d icell2d icon iconn iconr "
    "icsubno icvert id id1 id2 idcxs idv ievt ifno iperats irch irhospec irptno iv ivertcon "
    "iviscspec ja lakein lakeno lakeout mawno number outletno rno uzfno"
)
ONE_BASED = frozenset(_ONE_BASED_WORDS.split())


def _shift(name, value, step):
    """One-based file id to FloPy's zero-based id (``step`` -1) or back (``step`` +1)."""
    if name not in ONE_BASED or isinstance(value, tuple) or not isinstance(value, int):
        return value
    # A negative id (an SFR downstream reach) keeps its sign and shifts in size, as FloPy
    # shifts it: -2 in the file is -1 in Python and goes back as -2.
    if value < 0:
        return value - step
    return value + step


# Settings whose first value is a one-based id: SFR's DIVERSION names its diversion.
_SETTING_IDS = {"diversion": "idv"}


def _shift_row(bases, row, step):
    """Shift every id in one row; ``bases`` names the member of each entry."""
    out = [_shift(b, v, step) for b, v in zip(bases, row)]
    for i in range(len(out) - 1):
        word = row[i].lower() if isinstance(row[i], str) else None
        if word in _SETTING_IDS and bases[i + 1] == bases[i]:
            out[i + 1] = _shift(_SETTING_IDS[word], out[i + 1], step)
    return out


def _column(values):
    if all(isinstance(v, float) for v in values):
        return float
    if all(isinstance(v, int) and not isinstance(v, bool) for v in values):
        return int
    return object


class MFData:
    """One variable of a package: ``.array``, ``get_data``, ``set_data`` and ``has_data``."""

    def __init__(self, package, name, info):
        self._p = package
        self.name = name
        self._kind, self._shape, self._block, self._is_array, members = info
        # An MVR inside a model names packages only: its optional model names are not in
        # the rows, and FloPy gives them no columns.
        local = package._model is not None
        self._members = [m for m in members if not (local and m[3] and m[0].startswith("mname"))]

    def __repr__(self):
        return f"{self._p.package_name}.{self.name}: {self.get_data()!r}"

    def _kpers(self):
        return [k - 1 for k in self._p._native("indices", "period")]

    @property
    def _periodic(self):
        return self._block == "period"

    def _shape_of(self):
        return self._p._model_shape(self._shape) if self._p._model else None

    def _raw(self, key):
        kper = None if key is None else int(key) + 1
        shape = self._shape_of() if self._is_array else None
        n = int(np.prod(shape)) if shape else 0
        return self._p._native("get", self.name, kper, n), shape

    def _view(self, key):
        raw, shape = self._raw(key)
        if raw is None:
            return None
        if self._is_array:
            out = raw.astype(np.int32) if self._kind == "integer" else raw
            if self.name in ONE_BASED:
                out = out - 1
            return out.reshape(shape) if shape and out.size == np.prod(shape) else out
        if isinstance(raw, list):
            return self._records(raw)
        if isinstance(raw, tuple):
            return self._records([raw])
        return raw

    def _repeat(self, shape):
        """How often a member such as PXDP, shaped ``(nseg-1)``, repeats; None if once."""
        s = shape.strip("()").replace(" ", "")
        if not s.endswith("-1"):
            return None
        n = self._p._native("get", s[:-2], None, 0)
        return None if n is None else int(n) - 1

    def _names(self, width):
        """(field names, member each field belongs to), named as FloPy names them: PXDP
        repeated NSEG-1 times gives pxdp1, pxdp2, ...; a last member that repeats, such as
        the vertex list of cell2d, gives icvert_0, icvert_1, ... up to the widest row; a
        keystring such as mawsetting gives mawsetting, mawsetting_data, mawsetting_data_1."""
        names, bases = [], []
        for m, shape, kind, _ in self._members:
            if m == "aux":
                aux = list(self._p._aux_names())
                names += aux
                bases += aux
                continue
            count = self._repeat(shape)
            new = [m] if count is None else [f"{m}{k + 1}" for k in range(count)]
            if kind == "keystring":
                new = [m, f"{m}_data"]
            names += new
            bases += [m] * len(new)
        if names and len(names) < width:
            extra = width - len(names)
            if self._members[-1][2] == "keystring":
                names += [f"{names[-1]}_{k + 1}" for k in range(extra)]
                bases += [bases[-1]] * extra
            else:
                last = names.pop()
                names += [f"{last}_{k}" for k in range(extra + 1)]
                bases = bases[:-1] + [last] * (extra + 1)
        return names, bases

    def _keywords(self):
        """Words every row repeats, such as SAVE or HEAD FILEOUT: FloPy gives them no
        column, so they leave on reading and come back on writing."""
        return {m for m, _, kind, optional in self._members if kind == "keyword" and not optional}

    def _file_row(self, row):
        """A row in FloPy's columns as the file's entries: ids one-based, keywords back."""
        vals = iter(v.item() if isinstance(v, np.generic) else v for v in tuple(row))
        words = self._keywords()
        bases = self._names(len(tuple(row)) + len(words))[1]
        out = [b.upper() if b in words else next(vals, None) for b in bases]
        return [v for v in _shift_row(bases, out, 1) if v is not None]

    def _records(self, rows):
        width = max(len(r) for r in rows) if rows else 0
        has_names = any(m[0] == "boundname" for m in self._members)
        named = has_names and self._p._native("get", "boundnames", None, 0)
        if named or (self._members and self._members[-1][2] == "keystring"):
            # FloPy keeps a boundname column whenever BOUNDNAMES is on, named or not, and
            # the data column of a last keystring even when no row fills it.
            width = max(width, len(self._names(0)[0]))
        names, bases = self._names(width)
        if len(names) < width:
            return rows
        names, bases = names[:width], bases[:width]
        padded = [list(r) + [None] * (width - len(r)) for r in rows]
        cols = list(zip(*[_shift_row(bases, r[:width], -1) for r in padded])) or [()] * width
        words = self._keywords()
        keep = [i for i, b in enumerate(bases) if b not in words]
        names, cols = [names[i] for i in keep], [cols[i] for i in keep]
        rec = np.recarray(len(rows), dtype=[(n, _column(c)) for n, c in zip(names, cols)])
        for n, c in zip(names, cols):
            rec[n] = c
        return rec

    def has_data(self, key=None):
        """True when the files give this variable (for ``key``, the zero-based period)."""
        if self._periodic and key is None:
            return bool(self._kpers())
        return self._raw(key)[0] is not None

    def get_data(self, key=None, apply_mult=False):
        """The value; for period data with no ``key``, a dict from zero-based period (for
        arrays every period, None where the file gives none, as FloPy keys them).
        ``apply_mult`` is taken for FloPy's sake, but flors applies FACTOR as it reads a
        file, so the values always carry it; keeping them without it is not built yet."""
        if self._periodic and key is None:
            kpers = self._kpers()
            if self._is_array:
                return {k: self._view(k) if k in kpers else None for k in range(self._nper())}
            return {k: self._view(k) for k in kpers}
        return self._view(key)

    def _nper(self):
        return int(self._p._sim.get_package("tdis").nper.get_data())

    @property
    def array(self):
        """The value as an array in the model's grid shape (FloPy's ``.array``). Period
        data covers every period, each taking the last one given: a list per period (None
        before the first block and after an empty one), or arrays stacked as
        (nper, 1, nrow, ncol) with zeros before the first block."""
        if not self._periodic:
            return self.get_data()
        given, last, out = self.get_data(), None, []
        for k in range(self._nper()):
            v = given.get(k)
            if k in given and (v is not None or not self._is_array):
                last = v if v is None or len(v) else None
            out.append(last)
        return self._stack(out) if self._is_array else out

    def _stack(self, per):
        """Period arrays as one array; the per-layer ones get FloPy's layer axis."""
        first = next((a for a in per if a is not None), None)
        if first is None:
            return None
        fill = np.ones_like(first) if self._kind == "integer" else np.zeros_like(first)
        out = np.stack([fill if a is None else a for a in per])
        return out[:, np.newaxis] if "ncpl" in self._shape else out

    def set_data(self, data, key=None, multiplier=None):
        """Replace the value; a dict sets several zero-based periods at once. An array's
        ``multiplier`` (FloPy's FACTOR) is folded into the values written."""
        if multiplier is not None and not self._is_array:
            raise TypeError(f"{self.name} is not an array, so it takes no multiplier")
        if isinstance(data, dict):
            for k, v in data.items():
                self.set_data(v, k, multiplier)
            return
        if self._periodic and key is None:
            key = 0
        kper = None if key is None else int(key) + 1
        if self._is_array:
            shape = self._shape_of()
            values = np.asarray(data, dtype=float)
            layered = "nlay" in self._shape or "nodes" in self._shape
            if layered and shape and len(shape) > 1 and values.shape == shape[:1]:
                # FloPy reads a list of nlay values as one constant per layer, even when
                # ncol equals nlay and plain broadcasting would fill columns instead.
                values = values.reshape(shape[:1] + (1,) * (len(shape) - 1))
            values = np.broadcast_to(values, shape or values.shape)
            if multiplier is not None:
                values = values * float(multiplier)
            if self.name in ONE_BASED:
                values = values + 1
            ints = self._kind == "integer"
            self._p._native("set_array", self.name, values.ravel().tolist(), ints, kper)
        elif self._kind in ("recarray", "record") or isinstance(data, (list, np.ndarray)):
            if isinstance(data, (str, tuple)):
                data = [data if isinstance(data, tuple) else (data,)]
            rows = [self._file_row(r) for r in data]
            self._p._native("set_rows", self.name, rows, kper)
        else:
            self._p._native("set_scalar", self.name, data, kper)


# Attributes of the package object itself, never routed to a variable of the same name.
_OWN = frozenset({"package_type", "filename", "package_name"})


class MFPackage:
    """One input file: ``package_type``, ``filename``, ``package_name`` and its variables
    as attributes."""

    def __init__(self, sim, model, index, component, fname, pname):
        self._sim, self._model, self._i = sim, model, index
        self.package_type = component.split("-", 1)[1]
        self.filename = fname
        self.package_name = pname or self.package_type
        self._vars = None

    def __repr__(self):
        return f"package_name = {self.package_name}\nfilename = {self.filename}"

    @property
    def name(self):
        """[package_name], as FloPy gives it."""
        return [self.package_name]

    def _native(self, method, *args):
        owner = None if self._model is None else self._model.name
        return getattr(self._sim._s, method)(owner, self._i, *args)

    def _variables(self):
        if self._vars is None:
            self._vars = dict(self._native("variables"))
        return self._vars

    def _lookup(self, name):
        """(file name, info) of a variable, or None. FloPy spells STEADY-STATE as
        steady_state, so an underscore may stand for a hyphen."""
        found = self._variables()
        for n in (name.lower(), name.lower().replace("_", "-")):
            if n in found:
                return n, found[n]
        return None

    def __getattr__(self, name):
        if name.startswith("_"):
            raise AttributeError(name)
        hit = self._lookup(name)
        if hit is None:
            raise AttributeError(f"{self.package_type} package has no variable '{name}'")
        return MFData(self, *hit)

    def __setattr__(self, name, value):
        hit = None
        if not name.startswith("_") and name not in _OWN:
            hit = self._lookup(name)
        if hit is None:
            object.__setattr__(self, name, value)
        else:
            MFData(self, *hit).set_data(value)

    def _aux_names(self):
        aux = self._native("get", "auxiliary", None, 0)
        if aux is None:
            return ()
        # FloPy names the columns in lower case whatever case the file uses.
        names = aux if isinstance(aux, tuple) else (aux,)
        return [a.lower() for a in names if a.lower() != "auxiliary"]

    def _model_shape(self, shape):
        return self._model._shape_for(shape)

    @property
    def data_list(self):
        """Names of the variables this package can hold."""
        return list(self._variables())
