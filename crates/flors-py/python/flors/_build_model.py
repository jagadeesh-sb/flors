"""FloPy's model classes (ModflowGwf, ModflowGwt, ModflowGwe, ModflowPrt) for building,
and FloPy's ``flopy.mf6`` and ``flopy.mf6.modflow.mf*`` names for every class."""

import inspect
import os
import sys
import types

from . import _build_spec as spec
from . import _flors
from ._build_data import set_variable
from ._build_pkg import BuiltPackage, all_classes, with_signature
from ._sim import MFModel


class BuiltModel(MFModel):
    """A model made by its constructor; its name-file options are keyword arguments."""

    mtype = None

    def _build(self, bound):
        from . import _build_sim

        bound.apply_defaults()
        a = dict(bound.arguments)
        extra = a.pop("kwargs", {})
        if extra:
            raise TypeError(f"{type(self).__name__} got unexpected arguments {sorted(extra)}")
        if a["version"] != "mf6":
            raise ValueError("flors builds MODFLOW 6 models only")
        if os.path.normpath(a["model_rel_path"]) != os.curdir:
            raise NotImplementedError("model_rel_path is not built yet")
        simulation = a["simulation"]
        name = a["modelname"]
        nam = a["model_nam_file"] or f"{name}.nam"
        _flors.add_model(simulation._s, self.mtype, name, nam)
        MFModel.__init__(self, simulation, name, self.mtype)
        self.exe_name = a["exe_name"]
        for var in spec.variables(f"{self.mtype}-nam"):
            if var.block == "options" and var.arg in a:
                set_variable(self.name_file, var, a[var.arg])
        _build_sim.register_model(simulation, self)

    def remove_package(self, package_name):
        """Take a package out of the model: by object, name, type or file name."""
        if isinstance(package_name, BuiltPackage) or hasattr(package_name, "_i"):
            found = [package_name]
        else:
            hit = self.get_package(package_name)
            found = hit if isinstance(hit, list) else [] if hit is None else [hit]
        for pkg in found:
            _flors.remove_package(self.simulation._s, self.name, pkg._i)
            self.packagelist.remove(pkg)
            for p in self.packagelist:
                if p._i > pkg._i:
                    p._i -= 1
        self._dims = None


def _model_class(mtype):
    par = inspect.Parameter
    params = [
        par("simulation", par.POSITIONAL_OR_KEYWORD),
        par("modelname", par.POSITIONAL_OR_KEYWORD, default="model"),
        par("model_nam_file", par.POSITIONAL_OR_KEYWORD, default=None),
        par("version", par.POSITIONAL_OR_KEYWORD, default="mf6"),
        par("exe_name", par.POSITIONAL_OR_KEYWORD, default="mf6"),
        par("model_rel_path", par.POSITIONAL_OR_KEYWORD, default=os.curdir),
    ]
    for var in spec.variables(f"{mtype}-nam"):
        if var.block == "options":
            params.append(par(var.arg, par.POSITIONAL_OR_KEYWORD, default=None))
    params.append(par("kwargs", par.VAR_KEYWORD))
    name = spec.MODEL_CLASSES[mtype]
    cls = type(
        name,
        (BuiltModel,),
        {
            "mtype": mtype,
            "model_type": f"{mtype}6",
            "__doc__": f"A MODFLOW 6 {mtype.upper()} model, built with FloPy's arguments.",
            "__init__": with_signature(BuiltModel._build, params),
        },
    )
    cls.__module__ = f"flors.mf6.modflow.mf{mtype}"
    return cls


# FloPy's short names for the packages that can sit in a model or an exchange.
_SHORT = {"ModflowMvr": "ModflowGwfmvr", "ModflowGnc": "ModflowGwfgnc",
          "ModflowMvt": "ModflowGwtmvt", "ModflowMve": "ModflowGwemve"}  # fmt: skip


def classes():
    """Every class FloPy puts in ``flopy.mf6``, by name."""
    out = all_classes()
    for short, full in _SHORT.items():
        if full in out:
            out[short] = out[full]
    for mtype in spec.MODEL_CLASSES:
        cls = _model_class(mtype)
        out[cls.__name__] = cls
    return out


def install(mf6, package="flors"):
    """Put the classes in ``flors.mf6`` and FloPy's ``flors.mf6.modflow.mf*`` modules."""
    found = classes()
    mf6.__dict__.update(found)
    mf6.__all__ = sorted(set(getattr(mf6, "__all__", [])) | set(found))
    full = f"{package}.mf6.modflow"
    modflow = types.ModuleType(full, "FloPy's flopy.mf6.modflow names, served by flors.")
    modflow.__dict__.update(found)
    sys.modules[full] = modflow
    mf6.modflow = modflow
    for cls in found.values():
        leaf = cls.__module__.rsplit(".", 1)[1]
        mod = sys.modules.get(f"{full}.{leaf}")
        if mod is None:
            mod = types.ModuleType(f"{full}.{leaf}")
            sys.modules[f"{full}.{leaf}"] = mod
            setattr(modflow, leaf, mod)
        setattr(mod, cls.__name__, cls)
    return found
