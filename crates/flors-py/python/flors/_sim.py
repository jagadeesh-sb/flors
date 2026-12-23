"""FloPy's ``MFSimulation`` and ``MFModel`` for loading, editing, writing and running."""

import os
from pathlib import Path

import numpy as np

from . import _flors
from ._grids import StructuredGrid
from ._grids_poly import UnstructuredGrid, VertexGrid
from ._package import MFPackage

_DIMS = ("nlay", "nrow", "ncol", "ncpl", "nodes", "nja", "nvert")


def _find(packages, name, type_only=False):
    """FloPy's lookup: package name, package type, file name, then the first package whose
    name starts with ``name`` (so ``rch`` finds ``rcha_0``); only the type if ``type_only``."""
    n = name.lower()
    attrs = ("package_type",) if type_only else ("package_name", "package_type", "filename")
    for attr in attrs:
        hits = [p for p in packages if getattr(p, attr).lower() == n]
        if hits:
            return hits[0] if len(hits) == 1 else hits
    if not type_only:
        for p in packages:
            if p.package_name.lower().startswith(n):
                return p
    return None


def _named(sim, model, plist):
    out, seen = [], {}
    for i, (comp, fname, pname) in enumerate(plist):
        p = MFPackage(sim, model, i, comp, fname, pname)
        k = seen.get(p.package_type, 0)
        seen[p.package_type] = k + 1
        if pname is None and k:
            p.package_name = f"{p.package_type}_{k}"
        out.append(p)
    return out


class MFModel:
    """One model of a simulation: its packages by type or name, and its grid."""

    def __init__(self, sim, name, mtype):
        self.simulation = sim
        self.name = name
        self.model_type = f"{mtype}6"
        everything = _named(sim, self, sim._s.package_list(name))
        self.name_file = everything[0]
        self.packagelist = everything[1:]
        self._dims = None

    def __repr__(self):
        return f"name = {self.name}\nmodel_type = {self.model_type}"

    @property
    def package_names(self):
        """Package names in name-file order."""
        return [p.package_name for p in self.packagelist]

    def get_package(self, name=None, type_only=False):
        """A package by name, type, file name or name prefix; a list when several share
        the type."""
        if name is None:
            return self.packagelist
        return _find(self.packagelist, name, type_only)

    def __getattr__(self, name):
        if name.startswith("_") or "packagelist" not in self.__dict__:
            raise AttributeError(name)
        found = _find(self.packagelist, name)
        if found is None:
            raise AttributeError(f"model {self.name} has no package '{name}'")
        return found

    def _dis(self):
        for p in self.packagelist:
            if p.package_type in ("dis", "disv", "disu"):
                return p
        return None

    def get_grid_type(self):
        """'dis', 'disv', 'disu', or None when the model has no grid package."""
        dis = self._dis()
        return None if dis is None else dis.package_type

    def _dimensions(self):
        if self._dims is None:
            dis = self._dis()
            dims = {}
            for d in _DIMS:
                if dis is not None and d in dis._variables():
                    v = dis._native("get", d, None, 0)
                    if v is not None:
                        dims[d] = int(v)
            if "nodes" not in dims and "nlay" in dims:
                per = dims.get("ncpl", dims.get("nrow", 1) * dims.get("ncol", 1))
                dims["nodes"] = dims["nlay"] * per
            self._dims = dims
        return self._dims

    def _shape_for(self, shape):
        """A definition-file shape such as ``(ncol, nrow, nlay)`` as a numpy shape."""
        d = self._dimensions()
        grid = self.get_grid_type()
        spec = shape.strip("()").replace(" ", "")
        if spec == "nodes":
            return {
                "dis": (d.get("nlay"), d.get("nrow"), d.get("ncol")),
                "disv": (d.get("nlay"), d.get("ncpl")),
            }.get(grid, (d.get("nodes"),))
        if spec == "ncol*nrow;ncpl":
            return {"dis": (d.get("nrow"), d.get("ncol"))}.get(grid, (d.get("ncpl"),))
        names = [n for n in spec.split(",") if n][::-1]
        if not names or any(n not in d for n in names):
            return None
        return tuple(d[n] for n in names)

    @property
    def modelgrid(self):
        """The model's grid from its DIS, DISV or DISU package."""
        dis = self._dis()
        if dis is None:
            raise ValueError(f"model {self.name} has no discretisation package")
        opt = {
            "xoff": dis.xorigin.get_data() or 0.0,
            "yoff": dis.yorigin.get_data() or 0.0,
            "angrot": dis.angrot.get_data() or 0.0,
        }
        idomain = dis.idomain.array if dis.idomain.has_data() else None
        if dis.package_type == "dis":
            botm = dis.botm.array
            # FloPy fills a missing IDOMAIN with ones shaped (and typed) like botm.
            idomain = np.ones_like(botm) if idomain is None else idomain
            return StructuredGrid(
                dis.delc.array, dis.delr.array, dis.top.array, botm, idomain, **opt
            )
        verts = [(r.iv, r.xv, r.yv) for r in dis.vertices.array]
        cells = [[c for c in r if c is not None] for r in dis.cell2d.get_data().tolist()]
        if dis.package_type == "disv":
            botm = dis.botm.array
            idomain = np.ones_like(botm) if idomain is None else idomain
            return VertexGrid(verts, cells, dis.top.array, botm, idomain, **opt)
        if idomain is None:
            idomain = np.ones(len(dis.top.array), dtype=int)
        iac, ja, ihc = dis.iac.array, dis.ja.array, dis.ihc.array
        return UnstructuredGrid(
            verts,
            top=dis.top.array,
            botm=dis.bot.array,
            idomain=idomain,
            ncpl=_ncpl_from_ihc(ihc, iac),
            iac=iac,
            ja=ja,
            ihc=ihc,
            cell2d=cells,
            **opt,
        )


def _ncpl_from_ihc(ihc, iac):
    """Cells per layer from the layer numbers DISU keeps on the diagonal of IHC, as FloPy
    reads them; one layer when those numbers do not count up by one."""
    diagonal = ihc[np.concatenate(([0], np.cumsum(iac)[:-1]))]
    layers, counts = np.unique(diagonal, return_counts=True)
    if np.all(np.diff(layers) == 1):
        return counts
    return np.array([len(iac)])


class MFSimulation:
    """A MODFLOW 6 simulation: FloPy's ``MFSimulation``, built from nothing with the
    package classes of ``flors.mf6``, or loaded from files."""

    def __init__(
        self,
        sim_name="sim",
        version="mf6",
        exe_name="mf6",
        sim_ws=os.curdir,
        verbosity_level=1,
        write_headers=True,
        use_pandas=True,
        lazy_io=False,
        continue_=None,
        nocheck=None,
        memory_print_option=None,
        profile_option=None,
        maxerrors=None,
        print_input=None,
        hpc_data=None,
    ):
        """An empty simulation. ``verbosity_level``, ``write_headers``, ``use_pandas`` and
        ``lazy_io`` are accepted and have no effect yet."""
        from . import _build_sim

        options = {
            "continue_": continue_,
            "nocheck": nocheck,
            "memory_print_option": memory_print_option,
            "profile_option": profile_option,
            "maxerrors": maxerrors,
            "print_input": print_input,
            "hpc_data": hpc_data,
        }
        _build_sim.init(self, sim_name, version, exe_name, sim_ws, options)

    def register_ims_package(self, solution_file, model_list):
        """Solve the models of ``model_list`` with ``solution_file``, as FloPy does."""
        from . import _build_sim

        _build_sim.register_solution(self, solution_file, model_list)

    register_solution_package = register_ims_package

    @classmethod
    def load(
        cls,
        sim_name="modflowsim",
        version="mf6",
        exe_name="mf6",
        sim_ws=os.curdir,
        strict=True,
        verbosity_level=1,
        load_only=None,
        verify_data=False,
        write_headers=True,
        lazy_io=False,
        use_pandas=True,
    ):
        """Read ``mfsim.nam`` in ``sim_ws`` and every file it names."""
        if load_only is not None:
            raise NotImplementedError("load_only is not built yet; flors loads every package")
        nam = Path(sim_ws) / "mfsim.nam"
        if not nam.is_file():
            # A missing file is FileNotFoundError, not the ValueError a bad file gives.
            raise FileNotFoundError(f"no simulation name file at {nam}")
        self = cls.__new__(cls)
        self.name = sim_name
        self.exe_name = exe_name
        self._s = _flors.Simulation.load(os.fspath(sim_ws))
        self._s.ws = os.path.abspath(sim_ws)
        everything = _named(self, None, self._s.package_list(None))
        self.name_file = everything[0]
        self._packages = everything[1:]
        self._models = [MFModel(self, n, t) for n, t in self._s.models()]
        return self

    def __repr__(self):
        return f"sim_name = {self.name}\nsim_path = {self.sim_path}"

    @property
    def sim_path(self):
        """The workspace that write_simulation and run_simulation use."""
        return Path(self._s.ws)

    def set_sim_path(self, path):
        """Move the workspace; nothing is written until write_simulation."""
        self._s.ws = os.path.abspath(path)

    @property
    def model_names(self):
        """Model names in name-file order."""
        return [m.name for m in self._models]

    def get_model(self, model_name=None):
        """A model by name; the first model when no name is given."""
        if model_name is None:
            return self._models[0] if self._models else None
        for m in self._models:
            if m.name.lower() == model_name.lower():
                return m
        return None

    def get_package(self, package_name=None, type_only=False):
        """A simulation-level package (tdis, a solution, an exchange) by name or type."""
        if package_name is None:
            return self._packages
        return _find(self._packages, package_name, type_only)

    def __getattr__(self, name):
        if name.startswith("_") or "_packages" not in self.__dict__:
            raise AttributeError(name)
        found = _find(self._packages, name)
        if found is None:
            raise AttributeError(f"simulation has no package '{name}'")
        return found

    def write_simulation(self, ext_file_action=None, silent=False):
        """Write every input file into ``sim_path``."""
        self._s.write()

    def write(self):
        """Write every input file into ``sim_path``."""
        self._s.write()

    def run_simulation(self, silent=None, pause=False, report=False, processors=None, **kw):
        """Run MODFLOW 6 in ``sim_path``: (success, []) as FloPy returns it."""
        if report:
            raise NotImplementedError("report=True is not built yet; read the list file")
        if processors is not None:
            raise NotImplementedError("parallel runs are not built yet")
        return self._s.run(os.fspath(self.exe_name)), []

    def run(self, exe=None):
        """Run MODFLOW 6 in ``sim_path`` with ``exe`` (default: the load's exe_name)."""
        return self._s.run(os.fspath(exe or self.exe_name))


Simulation = MFSimulation
