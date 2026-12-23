"""A constructor argument as FloPy takes it, turned into flors values.

FloPy accepts the same variable in many forms: an array as a scalar, a list of layer
values, a list of layer arrays or a numpy array; list data as a list of rows, a recarray
or a dict of periods; a record as a word, a list or rows. These functions bring each form
to the calls the native package takes.
"""

import numpy as np

from ._package import ONE_BASED, MFData


def _scalar(v):
    return isinstance(v, (bool, int, float, np.integer, np.floating))


def _periods(value):
    """Period data as {zero-based period: data}; anything but a dict is period 0."""
    if isinstance(value, dict):
        return {int(k): v for k, v in value.items()}
    return {0: value}


def set_variable(pkg, var, value):
    """Set one definition variable ``var`` of built package ``pkg`` from a FloPy value."""
    if value is None:
        return
    if var.is_array:
        if var.periodic:
            for k, v in _periods(value).items():
                _set_array(pkg, var, v, k)
        else:
            _set_array(pkg, var, value, None)
    elif var.kind == "keyword":
        _set_keyword(pkg, var, value)
    elif var.kind in ("record", "recarray", "keystring") or (var.kind == "string" and var.shape):
        if var.periodic:
            for k, v in _periods(value).items():
                _set_rows(pkg, var, v, k)
        else:
            _set_rows(pkg, var, value, None)
    elif var.periodic:
        for k, v in _periods(value).items():
            pkg._native("set_scalar", var.name, v, k + 1)
    else:
        pkg._native("set_scalar", var.name, _plain(value), None)


def _plain(v):
    if isinstance(v, np.generic):
        return v.item()
    return v


def _set_keyword(pkg, var, value):
    if var.periodic:
        for k, v in _periods(value).items():
            if v:
                pkg._native("set_scalar", var.name, True, k + 1)
        return
    if isinstance(value, str):
        value = True
    if value:
        pkg._native("set_scalar", var.name, bool(value), None)


def _layers(pkg, var):
    """Layers of the model's grid when ``var`` is given per layer, else None."""
    if not var.layered or pkg._model is None:
        return None
    dims = pkg._model._dimensions()
    if pkg._model.get_grid_type() in ("dis", "disv") and "nlay" in dims:
        return dims["nlay"]
    return None


def _set_array(pkg, var, value, kper):
    """FloPy writes a scalar as CONSTANT and a list of layer scalars as LAYERED CONSTANT;
    flors does the same, so the files read the way FloPy's do. Anything else is a full
    array, broadcast to the grid by ``MFData.set_data``."""
    if isinstance(value, dict):
        raise NotImplementedError(
            f"{var.arg}: arrays given as a dict (factor, iprn, external files) are not "
            "built yet; give the values"
        )
    ints = var.kind == "integer"
    key = None if kper is None else kper + 1
    if pkg._model is not None:
        pkg._model._dims = None
    one_based = var.name in ONE_BASED
    if _scalar(value) and not one_based:
        pkg._native("set_constant", var.name, [float(value)], ints, False, key)
        return
    nlay = _layers(pkg, var)
    if isinstance(value, np.ndarray) and value.ndim == 1 and nlay and len(value) == nlay:
        value = value.tolist()
    if isinstance(value, (list, tuple)) and nlay and len(value) == nlay:
        if all(_scalar(v) for v in value) and not one_based:
            values = [float(v) for v in value]
            pkg._native("set_constant", var.name, values, ints, True, key)
            return
        value = _stack_layers(pkg, var, value)
    data = MFData(pkg, var.name, pkg._variables()[var.name])
    data.set_data(value, key=kper)


def _stack_layers(pkg, var, layers):
    """A list holding one value or array per layer, mixed, as one array."""
    shape = pkg._model._shape_for(var.shape)
    per = shape[1:] if shape else None
    return np.stack([np.broadcast_to(np.asarray(v, dtype=float), per) for v in layers])


def _cell_width(pkg):
    """Numbers in a cell id of the model's grid: 3 for DIS, 2 for DISV, 1 for DISU."""
    grid = pkg._model.get_grid_type() if pkg._model is not None else None
    return {"dis": 3, "disv": 2, "disu": 1}.get(grid)


def _members(pkg, var):
    return pkg._variables()[var.name][4]


def _group_cells(pkg, var, row):
    """FloPy takes a cell id spread over the row, ``(lay, row, col, q)``, as well as
    ``((lay, row, col), q)``; regroup the spread form."""
    width = _cell_width(pkg)
    members = _members(pkg, var)
    if not width or not members or members[0][1] != "(ncelldim)":
        return tuple(row)
    first = row[0]
    if isinstance(first, (tuple, list, np.ndarray)):
        return (tuple(int(c) for c in first),) + tuple(row[1:])
    if isinstance(first, (int, np.integer)) and len(row) > width:
        return (tuple(int(c) for c in row[:width]),) + tuple(row[width:])
    return tuple(row)


def _rows_of(value):
    """Rows of list data: a recarray, a list of rows, or one row."""
    if isinstance(value, np.ndarray) and value.dtype.names:
        return [tuple(r) for r in value]
    if isinstance(value, np.ndarray):
        return [tuple(r) for r in value.tolist()]
    if isinstance(value, (str, int, float)):
        return [(value,)]
    rows = list(value)
    if rows and not isinstance(rows[0], (tuple, list, np.void, np.ndarray)):
        return [tuple(rows)]
    return [tuple(r) for r in rows]


def _set_rows(pkg, var, value, kper):
    key = None if kper is None else kper + 1
    if var.kind == "record":
        rows = [record_row(var.parts, r) for r in _record_rows(value)]
        pkg._native("set_rows", var.name, rows, key)
        return
    if var.kind == "string":
        words = [value] if isinstance(value, str) else [str(v) for v in value]
        pkg._native("set_record", var.name, words, key)
        return
    rows = [_group_cells(pkg, var, r) for r in _rows_of(value)]
    kinds = _row_kinds(pkg, var)
    rows = [_typed(r, kinds) for r in rows]
    MFData(pkg, var.name, pkg._variables()[var.name]).set_data(rows, key=kper)


def _row_kinds(pkg, var):
    """The kind of each entry a user gives in a row, in order: keywords FloPy leaves out
    are skipped and ``aux`` stands for one real per AUXILIARY name."""
    out = []
    for name, _, kind, optional in _members(pkg, var):
        if name == "aux":
            out += ["double"] * len(pkg._aux_names())
        elif kind != "keyword" or optional:
            out.append(kind)
    return out


def _typed(row, kinds):
    """Whole numbers given for real members become reals, as FloPy stores them."""
    out = list(row)
    for n, kind in enumerate(kinds[: len(out)]):
        v = out[n]
        if kind == "double" and isinstance(v, (int, np.integer)) and not isinstance(v, bool):
            out[n] = float(v)
    return tuple(out)


def _record_rows(value):
    """A record given as a word (``"m.hds"``), as one row, or as several rows."""
    if isinstance(value, str):
        return [tuple(value.split())]
    if _scalar(value):
        return [(value,)]
    rows = list(value)
    if rows and all(isinstance(r, (tuple, list)) for r in rows):
        return [tuple(r) for r in rows]
    return [tuple(rows)]


def record_row(parts, values):
    """One record as the words of its file line. A keyword member that is not optional is
    put in (FloPy leaves ``SAVE`` and ``FILEOUT`` out of the data); one the data already
    spells is kept; an optional one is written when the data gives it or True. A tagged
    member (``INNER_RCLOSE 1e-6``) gets its name in front. A keystring member takes the
    rest of the values."""
    vals = [_plain(v) for v in values]
    out = []
    for n, (name, kind, optional, tagged) in enumerate(parts):
        nxt = vals[0] if vals else None
        named = isinstance(nxt, str) and nxt.lower() == name.lower()
        if kind == "keyword":
            if named:
                out.append(vals.pop(0))
            elif nxt is True:
                vals.pop(0)
                out.append(name.upper())
            elif not optional:
                out.append(name.upper())
            continue
        if kind == "keystring" or n == len(parts) - 1:
            out.extend(vals)
            vals = []
            break
        if tagged and vals:
            out.append(vals.pop(0) if named else name.upper())
        if vals:
            out.append(vals.pop(0))
    return out + vals
