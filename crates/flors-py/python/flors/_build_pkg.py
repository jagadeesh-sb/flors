"""The package classes FloPy generates (ModflowGwfdis, ModflowGwfchd, ModflowTdis, ...),
generated here from the same MODFLOW 6 definition files, at import time."""

import inspect

from . import _build_spec as spec
from . import _flors
from ._build_data import set_variable
from ._package import MFPackage

# Native calls that are free functions of the build module rather than methods of the
# loaded simulation; a built package routes them with itself as the first arguments.
_BUILD_CALLS = frozenset(
    {"set_constant", "set_record", "fill_defaults", "unset", "add_continuous"}
)

# Components a package class is made for that need a parent this pass does not build.
_NOT_BUILT_PARENTS = frozenset({"utl-laktab", "utl-sfrtab", "utl-spc", "utl-spca"})


def parent_kind(component):
    """'simulation', 'model', 'package' (a child such as utl-ts) or 'either' (MVR, GNC,
    MVT and MVE sit in a model or in an exchange)."""
    prefix, short = component.split("-", 1)
    if prefix in ("sim", "sln", "exg"):
        return "simulation"
    if component == "utl-obs":
        return "either"
    if prefix == "utl":
        return "model" if component in _NOT_BUILT_PARENTS else "package"
    if short in ("mvr", "gnc", "mvt", "mve"):
        return "either"
    return "model"


def _numbered(fname, n):
    stem, dot, ext = fname.rpartition(".")
    return f"{stem}_{n}.{ext}" if dot and stem else f"{fname}_{n}"


def model_names(model, ptype, multi, filename, pname):
    """FloPy's file and package names for a new model package: file ``<model>.<type>``,
    then ``<model>_0.<type>``, ...; package name the type, or ``<type>_0``, ``<type>_1``
    for types a model may hold several of."""
    taken = {p.filename.lower() for p in model.packagelist}
    if filename is None:
        filename = f"{model.name}.{ptype}"
        n = 0
        base = filename
        while filename.lower() in taken:
            filename = _numbered(base, n)
            n += 1
    if pname is None:
        if multi:
            names = {p.package_name for p in model.packagelist}
            n = 0
            while f"{ptype}_{n}" in names:
                n += 1
            pname = f"{ptype}_{n}"
        else:
            pname = ptype
    return filename, pname


class BuiltPackage(MFPackage):
    """A package made by its constructor, as FloPy's generated classes are."""

    component = None
    _extra = ()

    def _native(self, method, *args):
        if method in _BUILD_CALLS:
            owner = None if self._model is None else self._model.name
            return getattr(_flors, method)(self._sim._s, owner, self._i, *args)
        return super()._native(method, *args)

    def __getattr__(self, name):
        children = self.__dict__.get("_children")
        if children and name in children:
            return children[name]
        return super().__getattr__(name)

    def _attach(self, parent, filename, pname):
        """Add the native package and register this object with its owner."""
        from . import _build_sim

        if parent_kind(self.component) == "simulation":
            _build_sim.attach(self, parent, filename, pname)
            return
        model = parent
        multi = spec.components()[self.component][0]
        ptype = self.component.split("-", 1)[1]
        if not multi:
            for old in [p for p in model.packagelist if p.package_type == ptype]:
                model.remove_package(old)
        elif pname is not None and any(p.package_type == ptype for p in model.packagelist):
            # FloPy's register_package: a given name already in the model replaces the
            # latest package holding it, once a package of this type is there.
            named = [p for p in model.packagelist if p.package_name == pname]
            if named:
                model.remove_package(named[-1])
        fname, pname = model_names(model, ptype, multi, filename, pname)
        i = _flors.add_package(parent.simulation._s, model.name, self.component, fname, pname)
        MFPackage.__init__(self, parent.simulation, model, i, self.component, fname, pname)
        model.packagelist.append(self)
        model._dims = None

    def _fill(self, given):
        """Definition defaults first, as FloPy's signature gives them, then the values
        given; a value given as None takes the default out again."""
        from ._build_child import ensure_groups

        ensure_groups(self)
        self._native("fill_defaults")
        for var in spec.variables(self.component):
            if var.arg not in given:
                continue
            value = given[var.arg]
            if var.child or (self.component == "utl-obs" and var.name == "continuous"):
                from ._build_child import build_child

                build_child(self, var, value)
                continue
            self._native("unset", var.name, 1 if var.periodic else None)
            set_variable(self, var, value)


def with_signature(body, params):
    """An ``__init__`` that binds its arguments to ``params`` and calls ``body`` with
    them, and that ``inspect.signature`` shows as FloPy's."""

    def __init__(self, *args, **kwargs):
        body(self, sig.bind(*args, **kwargs))

    sig = inspect.Signature(params)
    self_param = inspect.Parameter("self", inspect.Parameter.POSITIONAL_OR_KEYWORD)
    __init__.__signature__ = inspect.Signature([self_param, *params])
    return __init__


def _init(self, bound):
    given = dict(bound.arguments)
    extra = given.pop("kwargs", {})
    unknown = sorted(set(extra) - {"child_builder_call"})
    if unknown:
        raise TypeError(f"{type(self).__name__} got unexpected arguments {unknown}")
    parent = given.pop(next(iter(bound.signature.parameters)))
    if given.pop("loading_package", False):
        raise NotImplementedError("loading_package=True is not built yet; use load")
    filename, pname = given.pop("filename", None), given.pop("pname", None)
    # FloPy stores a given package name in lower case, and matches names that way.
    pname = None if pname is None else pname.lower()
    kind = parent_kind(self.component)
    if (
        self.component in _NOT_BUILT_PARENTS
        or kind == "package"
        or (kind == "either" and not hasattr(parent, "packagelist"))
    ):
        raise NotImplementedError(f"{type(self).__name__} as a separate package is not built yet")
    self._extras = {k: given.pop(k) for k in self._extra if k in given}
    self._children = {}
    self._attach(parent, filename, pname)
    self._fill(given)


def _parameters(component):
    """FloPy's constructor signature for a component."""
    kind = parent_kind(component)
    first = {
        "simulation": "simulation",
        "model": "model",
        "package": "parent_package",
        "either": "parent_model_or_package",
    }[kind]
    par = inspect.Parameter
    out = [
        par(first, par.POSITIONAL_OR_KEYWORD),
        par("loading_package", par.POSITIONAL_OR_KEYWORD, default=False),
    ]
    extra = ()
    if component.startswith("exg-"):
        etype = component[4:7].upper() + "6-" + component[7:].upper() + "6"
        extra = ("exgtype", "exgmnamea", "exgmnameb")
        out += [
            par("exgtype", par.POSITIONAL_OR_KEYWORD, default=etype),
            par("exgmnamea", par.POSITIONAL_OR_KEYWORD, default=None),
            par("exgmnameb", par.POSITIONAL_OR_KEYWORD, default=None),
        ]
    seen = {p.name for p in out}
    for v in spec.variables(component):
        if v.arg in seen:
            continue
        seen.add(v.arg)
        out.append(par(v.arg, par.POSITIONAL_OR_KEYWORD, default=spec.default_value(v.default)))
    out += [
        par("filename", par.POSITIONAL_OR_KEYWORD, default=None),
        par("pname", par.POSITIONAL_OR_KEYWORD, default=None),
        par("kwargs", par.VAR_KEYWORD),
    ]
    return out, extra


def make_class(component):
    """The FloPy-named class for one definition file."""
    params, extra = _parameters(component)
    name = spec.class_name(component)
    doc = (
        f"MODFLOW 6 {component} package, built from its definition file. The keyword "
        "arguments are FloPy 3.12.0's, one per definition variable."
    )
    cls = type(
        name,
        (BuiltPackage,),
        {
            "__init__": with_signature(_init, params),
            "__doc__": doc,
            "component": component,
            "package_abbr": component.split("-", 1)[1],
            "dfn_file_name": f"{component}.dfn",
            "_extra": extra,
        },
    )
    cls.__module__ = f"flors.mf6.modflow.{spec.module_name(component)}"
    return cls


def all_classes():
    """Every package class, by FloPy class name."""
    out = {}
    for comp in spec.components():
        if spec.buildable(comp):
            cls = make_class(comp)
            out[cls.__name__] = cls
    return out
