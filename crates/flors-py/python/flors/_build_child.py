"""Child packages of a built package: FloPy's ``observations=`` and ``timeseries=``
arguments and the ``pkg.obs`` and ``pkg.ts`` groups with ``initialize`` and
``append_package``. Only OBS and TS children are built; the others (TAS, ATS, TVK, TVS,
NCF, HPC, GNC and the exchange MVR, MVT and MVE) are not built yet."""

import inspect
import os
from functools import cache

from . import _build_spec as spec
from . import _flors
from ._build_data import set_variable
from ._package import MFPackage

BUILT = {"obs": "utl-obs", "ts": "utl-ts"}


class ChildPackage(MFPackage):
    """One child file, addressed through its parent."""

    def __init__(self, parent, j, component, fname):
        self._parent, self._j = parent, j
        MFPackage.__init__(self, parent._sim, parent._model, parent._i, component, fname, None)

    def _native(self, method, *args):
        owner = None if self._model is None else self._model.name
        call = getattr(_flors, f"child_{method}")
        return call(self._sim._s, owner, self._parent._i, self._j, *args)


def _default_name(parent_file, ctype, taken):
    """FloPy's ``next_default_file_path``: ``m.ghb.obs``, then ``m.ghb0.obs``, ..."""
    stem, dot, ext = os.path.basename(parent_file).rpartition(".")
    if not dot:
        stem, ext = ext, ""
    name = f"{stem}.{ext}.{ctype}"
    n = 0
    while name.lower() in taken:
        name = f"{stem}.{ext}{n}.{ctype}"
        n += 1
    return name


class ChildGroup:
    """FloPy's ``pkg.obs`` or ``pkg.ts``: the children of one type, with ``initialize``
    and ``append_package``; attributes reach the first child."""

    def __init__(self, parent, ctype, record):
        object.__setattr__(self, "_parent", parent)
        object.__setattr__(self, "_ctype", ctype)
        object.__setattr__(self, "_record", record)
        object.__setattr__(self, "_items", [])

    def __len__(self):
        return len(self._items)

    def __getitem__(self, k):
        return self._items[k]

    def __iter__(self):
        return iter(self._items)

    def __getattr__(self, name):
        if name.startswith("_") or not self._items:
            raise AttributeError(name)
        return getattr(self._items[0], name)

    def __setattr__(self, name, value):
        if not self._items:
            raise AttributeError(f"no {self._ctype} package to set {name} on")
        var = _var(self._items[0].component, name)
        set_variable(self._items[0], var, value)

    def _sync_record(self):
        rows = [[f"{self._ctype.upper()}6", "FILEIN", c.filename] for c in self._items]
        p = self._parent
        if rows:
            p._native("set_rows", self._record, rows, None)
        else:
            p._native("unset", self._record, None)

    def _new(self, filename, data):
        p = self._parent
        taken = {c.filename.lower() for c in self._items}
        fname = filename or _default_name(p.filename, self._ctype, taken)
        owner = None if p._model is None else p._model.name
        comp = BUILT[self._ctype]
        j = _flors.add_child(p._sim._s, owner, p._i, comp, fname)
        child = ChildPackage(p, j, comp, fname)
        child.component = comp
        self._items.append(child)
        self._sync_record()
        _fill(child, self._ctype, data)
        return child

    def _initialize(self, data):
        """Replace every child of this type with one built from ``data``."""
        p = self._parent
        owner = None if p._model is None else p._model.name
        _flors.remove_children(p._sim._s, owner, p._i, BUILT[self._ctype])
        self._items.clear()
        _renumber(p)
        return self._new(data.pop("filename", None), data)

    def _append(self, data):
        """Add one more child of this type."""
        return self._new(data.pop("filename", None), data)


@cache
def group_class(ctype):
    """FloPy's ``UtlobsPackages`` or ``UtltsPackages``: ``initialize`` and
    ``append_package`` take the child's variables in definition order, then ``filename``
    and ``pname``, so positional arguments bind as in FloPy."""
    par = inspect.Parameter
    names = [v.arg for v in spec.variables(BUILT[ctype])] + ["filename", "pname"]
    params = [par("self", par.POSITIONAL_OR_KEYWORD)]
    params += [par(n, par.POSITIONAL_OR_KEYWORD, default=None) for n in names]
    sig = inspect.Signature(params)

    def given(args, kwargs):
        data = dict(sig.bind(*args, **kwargs).arguments)
        data.pop("self")
        data.pop("pname", None)
        return data

    def initialize(*args, **kwargs):
        return args[0]._initialize(given(args, kwargs))

    def append_package(*args, **kwargs):
        return args[0]._append(given(args, kwargs))

    initialize.__signature__ = append_package.__signature__ = sig
    body = {"initialize": initialize, "append_package": append_package}
    return type(f"Utl{ctype}Packages", (ChildGroup,), body)


def _renumber(parent):
    """Native positions of the children left after a removal. The native list keeps their
    order, so a child of another type that sat after the removed ones moves up."""
    kids = sorted((c for g in parent._children.values() for c in g._items), key=lambda c: c._j)
    for j, child in enumerate(kids):
        child._j = j


def _var(component, arg):
    for v in spec.variables(component):
        if v.arg == arg or v.name == arg:
            return v
    raise AttributeError(f"{component} has no variable '{arg}'")


def _fill(child, ctype, data):
    for key, value in data.items():
        if ctype == "obs" and key == "continuous":
            _continuous(child, value)
        elif value is not None:
            set_variable(child, _var(child.component, key), value)


def _continuous(pkg, blocks):
    """FloPy's ``continuous``: output file (or (file, "binary")) to observation rows."""
    for key, rows in blocks.items():
        if isinstance(key, tuple):
            fileout, binary = key[0], len(key) > 1 and key[1] == "binary"
        else:
            fileout, binary = key, False
        pkg._native("add_continuous", fileout, binary, [list(r) for r in rows])


def build_child(parent, var, value):
    """A constructor's child-package argument: data for an OBS or TS child. For a model's
    own OBS package, ``continuous`` is its data."""
    if var.name == "continuous":
        _continuous(parent, value)
        return
    groups = parent._children
    if var.child not in BUILT:
        if value is None:
            return
        raise NotImplementedError(
            f"{var.arg}: {var.child.upper()} child packages are not built yet"
        )
    group = groups.setdefault(var.child, group_class(var.child)(parent, var.child, var.name))
    if value is None:
        return
    if not isinstance(value, dict):
        key = "continuous" if var.child == "obs" else "timeseries"
        group.initialize(**{key: value})
        return
    known = {v.arg for v in spec.variables(BUILT[var.child])} | {"filename", "continuous"}
    data = {k: v for k, v in value.items() if isinstance(k, str) and k in known}
    rest = {k: v for k, v in value.items() if not (isinstance(k, str) and k in known)}
    if rest:
        data["continuous" if var.child == "obs" else "timeseries"] = rest
    group.initialize(**data)


def ensure_groups(parent):
    """Empty ``obs`` and ``ts`` groups on a package that can hold them, so ``pkg.ts.
    initialize(...)`` works when the constructor gave no data, as in FloPy."""
    for var in spec.variables(parent.component):
        if var.child in BUILT:
            group = group_class(var.child)(parent, var.child, var.name)
            parent._children.setdefault(var.child, group)
