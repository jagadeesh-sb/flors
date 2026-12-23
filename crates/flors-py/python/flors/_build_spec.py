"""FloPy's constructor arguments, worked out from the MODFLOW 6 definition files.

FloPy 3.12.0 generates one class per definition file and names each keyword argument
after a definition variable. The few places where it does not are kept here: the
``*_filerecord`` records that name a child package take the child's data instead (under
the names below), Python keywords get a trailing underscore (``continue_``), and hyphens
become underscores (``steady_state``).
"""

import ast
import keyword
from functools import cache

from . import _flors

# The argument FloPy gives a child package in place of its file record, by child type.
# A table, not a rule: FloPy takes these names from its own copy of the definition files.
CHILD_ARGS = {
    "ts": "timeseries",
    "obs": "observations",
    "tas": "timearrayseries",
    "ncf": "packagedata",
    "tvk": "perioddata",
    "tvs": "perioddata",
    "ats": "ats_perioddata",
    "gnc": "gncdata",
    "mvr": "perioddata",
    "mvt": "perioddata",
    "mve": "perioddata",
    "hpc": "hpc_data",
}

# Model types and the FloPy class name of each.
MODEL_CLASSES = {
    "gwf": "ModflowGwf",
    "gwt": "ModflowGwt",
    "gwe": "ModflowGwe",
    "prt": "ModflowPrt",
}


class Var:
    """One top-level variable of a definition file."""

    __slots__ = (
        "arg",
        "block",
        "child",
        "default",
        "is_array",
        "kind",
        "layered",
        "members",
        "name",
        "optional",
        "parts",
        "shape",
    )

    def __init__(self, row):
        self.block, self.name, self.kind, self.shape, flags, self.default, self.members = row
        self.optional, self.layered, self.is_array = flags[0], flags[4], flags[5]
        self.child = None
        self.parts = ()
        self.arg = python_name(self.name)

    @property
    def periodic(self):
        return self.block == "period"


def python_name(name):
    """A definition name as FloPy spells it in Python."""
    out = name.replace("-", "_")
    return out + "_" if keyword.iskeyword(out) else out


def default_value(text):
    """A definition default as a Python value: 1.0, 2, True or a tuple of rows."""
    if text is None:
        return None
    t = text.strip()
    if t.lower() in ("true", "false"):
        return t.lower() == "true"
    try:
        return ast.literal_eval(t)
    except (ValueError, SyntaxError):
        try:
            return float(t)
        except ValueError:
            return t


def _child_of(var):
    """The child type a ``*_filerecord`` names (``ts`` for ``ts6 filein ts6_filename``)."""
    if var.kind != "record" or not var.name.endswith("_filerecord"):
        return None
    first = var.members[0] if var.members else ""
    if first.endswith("6") and "filein" in var.members and first[:-1] in CHILD_ARGS:
        return first[:-1]
    return None


@cache
def components():
    """Component name to (multi_package, file type) for every definition file."""
    return {c: (multi, ftype) for c, multi, ftype in _flors.spec_components()}


@cache
def variables(component):
    """The variables a constructor takes, in definition order, as ``Var``s."""
    rows = _flors.spec_variables(component)
    # Record members as (name, kind, optional, tagged), for writing a record's line.
    inner = {(r[0], r[1]): (r[1], r[2], r[4][0], r[4][6]) for r in rows if r[4][1]}
    out = []
    for row in rows:
        _, in_record, block_var, removed = row[4][:4]
        if in_record or block_var or removed:
            continue
        v = Var(row)
        v.parts = tuple(inner.get((v.block, m), (m, "", False, False)) for m in v.members)
        v.child = _child_of(v)
        if v.child:
            v.arg = CHILD_ARGS[v.child]
        out.append(v)
    return tuple(out)


def class_name(component):
    """FloPy's class name: ``gwf-chd`` is ModflowGwfchd, ``sim-tdis`` ModflowTdis,
    ``sln-ims`` ModflowIms, ``exg-gwfgwt`` ModflowGwfgwt, ``utl-obs`` ModflowUtlobs."""
    prefix, short = component.split("-", 1)
    if prefix in ("sim", "sln", "exg"):
        return "Modflow" + short.capitalize()
    return "Modflow" + prefix.capitalize() + short


def module_name(component):
    """FloPy's module for the class: ``mfgwfchd``, ``mftdis``, ``mfims``, ``mfutlobs``."""
    prefix, short = component.split("-", 1)
    if prefix in ("sim", "sln", "exg"):
        return "mf" + short
    return "mf" + prefix + short


def buildable(component):
    """Components FloPy 3.12.0 has a package class for: not name files, and not the
    CHF and OLF models that FloPy 3.12.0 does not know."""
    if "-" not in component:
        return False
    prefix, short = component.split("-", 1)
    unknown = prefix in ("chf", "olf") or component in ("exg-chfgwf", "exg-olfgwf")
    return short != "nam" and not unknown
