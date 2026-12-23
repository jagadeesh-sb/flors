"""A simulation built from nothing: FloPy's ``MFSimulation(...)``, simulation-level
packages (TDIS, IMS, EMS, exchanges) and FloPy's rules for which solution solves which
model."""

import os

from . import _build_spec as spec
from . import _flors
from ._build_data import set_variable
from ._package import MFPackage


class _Ignored:
    """FloPy's ``sim.simulation_data``: settings flors accepts and does not use."""

    def __setattr__(self, name, value):
        object.__setattr__(self, name, value)


def init(sim, sim_name, version, exe_name, sim_ws, options):
    """Fill a new ``MFSimulation`` the way FloPy's constructor does."""
    if version != "mf6":
        raise ValueError(f"version {version!r}: flors builds MODFLOW 6 simulations only")
    sim.name = sim_name
    sim.exe_name = exe_name
    sim._s = _flors.new_simulation(sim_name, os.path.abspath(sim_ws))
    sim.name_file = MFPackage(sim, None, 0, "sim-nam", "mfsim.nam", None)
    sim._packages = []
    sim._models = []
    sim._built = {"tdis": None, "solutions": [], "group": [], "models": {}, "exchanges": []}
    sim.simulation_data = _Ignored()
    for var in spec.variables("sim-nam"):
        if var.block != "options" or var.arg not in options:
            continue
        value = options[var.arg]
        if var.child:
            if value is not None:
                raise NotImplementedError(f"{var.arg} is not built yet")
            continue
        set_variable(sim.name_file, var, value)


def _state(sim):
    if "_built" not in sim.__dict__:
        raise NotImplementedError(
            "adding simulation-level packages to a loaded simulation is not built yet"
        )
    return sim._built


def _reorder(sim):
    """The Python list in the native order: TDIS, solutions, exchanges."""
    st = _state(sim)
    tdis = [st["tdis"]] if st["tdis"] is not None else []
    for k, p in enumerate(st["solutions"]):
        p._i = 2 + k
    for k, p in enumerate(st["exchanges"]):
        p._i = 2 + len(st["solutions"]) + k
    sim._packages = tdis + st["solutions"] + st["exchanges"]


def _push_solutions(sim):
    st = _state(sim)
    order = [st["solutions"].index(p) for p in st["group"]]
    models = [st["models"].get(id(p), []) for p in st["solutions"]]
    _flors.set_solutions(sim._s, order, models)


def attach(pkg, sim, filename, pname):
    """Add a simulation-level package and register it as FloPy does."""
    st = _state(sim)
    comp = pkg.component
    short = comp.split("-", 1)[1]
    if comp == "sim-tdis":
        fname = filename or f"{sim.name}.tdis"
        _flors.add_package(sim._s, None, comp, fname, pname)
        MFPackage.__init__(pkg, sim, None, 1, comp, fname, pname)
        st["tdis"] = pkg
    elif comp.startswith("sln-"):
        old = _drop_same_name(sim, pname)
        taken = {p.filename for p in st["solutions"]}
        fname = filename or f"{sim.name}.{short}"
        if fname in taken:
            fname = _unique(fname, taken)
        # FloPy numbers an unnamed solution before counting it, so the first is ims_-1.
        pname = pname or f"{short}_{len(st['solutions']) - 1}"
        _flors.add_package(sim._s, None, comp, fname, pname)
        MFPackage.__init__(pkg, sim, None, 2 + len(st["solutions"]), comp, fname, pname)
        st["solutions"].append(pkg)
        _reorder(sim)
        if old is None:
            free = [m.name for m in sim._models if not _in_group(st, m.name)]
            register_solution(sim, pkg, free or None)
        else:
            # The new solution takes the old one's place in the group and its models.
            if old in st["group"]:
                st["group"][st["group"].index(old)] = pkg
            st["models"][id(pkg)] = st["models"].pop(id(old), [])
            _push_solutions(sim)
    else:
        etype = pkg._extras.get("exgtype") or (short[:3].upper() + "6-" + short[3:].upper() + "6")
        a, b = pkg._extras.get("exgmnamea"), pkg._extras.get("exgmnameb")
        if a is None or b is None:
            raise ValueError(f"{type(pkg).__name__} needs exgmnamea and exgmnameb")
        fname = filename or f"{sim.name}.{short}"
        taken = {p.filename for p in st["exchanges"]}
        if fname in taken:
            fname = _unique(fname, taken)
        _flors.add_exchange(sim._s, etype, fname, a, b, pname)
        # The index must be right before any attribute is set: the first lookup caches
        # the package's variables.
        i = 2 + len(st["solutions"]) + len(st["exchanges"])
        MFPackage.__init__(pkg, sim, None, i, comp, fname, pname)
        pkg.exgtype, pkg.exgmnamea, pkg.exgmnameb = etype, a, b
        st["exchanges"].append(pkg)
    _reorder(sim)


def _drop_same_name(sim, pname):
    """FloPy's register_solution_package: a solution given the name of one already there
    replaces it. Takes the old one out and returns it, or None."""
    st = _state(sim)
    old = next((p for p in st["solutions"] if pname and p.package_name == pname), None)
    if old is not None:
        _flors.remove_package(sim._s, None, old._i)
        st["solutions"].remove(old)
        _reorder(sim)
    return old


def _unique(fname, taken):
    stem, _, ext = fname.rpartition(".")
    n = 0
    while f"{stem}_{n}.{ext}" in taken:
        n += 1
    return f"{stem}_{n}.{ext}"


def _in_group(st, model):
    return any(
        model.lower() in (m.lower() for m in st["models"].get(id(p), [])) for p in st["group"]
    )


def register_solution(sim, solution, model_list):
    """FloPy's ``register_solution_package``: the listed models leave every other
    solution and join this one; with no list, the solution joins no group yet."""
    st = _state(sim)
    if isinstance(model_list, str):
        model_list = [model_list]
    if solution not in st["solutions"]:
        raise ValueError(f"{solution.filename} is not a solution of this simulation")
    if model_list is not None:
        gone = {m.lower() for m in model_list}
        for p in st["solutions"]:
            ms = st["models"].get(id(p), [])
            st["models"][id(p)] = [m for m in ms if m.lower() not in gone]
        if solution not in st["group"]:
            st["group"].append(solution)
        st["models"][id(solution)] = st["models"].get(id(solution), []) + list(model_list)
    _push_solutions(sim)


def register_model(sim, model):
    """A new model joins the first solution, as FloPy's ``register_model`` does."""
    st = _state(sim)
    sim._models.append(model)
    if st["solutions"]:
        register_solution(sim, st["solutions"][0], [model.name])


def remove_sim_package(sim, pkg):
    """Take a solution or an exchange out of the simulation."""
    st = _state(sim)
    _flors.remove_package(sim._s, None, pkg._i)
    for key in ("solutions", "exchanges", "group"):
        if pkg in st[key]:
            st[key].remove(pkg)
    st["models"].pop(id(pkg), None)
    _reorder(sim)
    _push_solutions(sim)
