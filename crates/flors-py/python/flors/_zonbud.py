"""FloPy's ``ZoneBudget6`` and ``ZoneFile6`` (``flopy.utils.zonbud``) on flors.

flors writes the zone and name files, runs zbud6 and reads its CSV; this module keeps
FloPy's names, arguments and attribute rules, and builds the record arrays FloPy returns.
"""

import os
import shutil
import sys
from pathlib import Path

import numpy as np

from . import _flors
from ._budgetfile import CellBudgetFile
from ._grdfile import MfGrdFile
from ._zonbud_tables import pivot_recarray, recarray_to_dataframe, records, volumetric_flux


def _resolve_exe(exe_name):
    """The program's absolute path, found as FloPy's ``mbase.resolve_exe`` finds it: on
    PATH, else from the caller's folder, with or without ``.exe``. zbud6 runs in
    ``model_ws``, so a name left relative would be looked up from there instead."""

    def resolve(name, checked):
        path, name = Path(name), str(name)
        if name in checked:
            return None
        checked.add(name)
        if exe := shutil.which(name):
            return shutil.which(str(Path(exe).resolve()))
        if not path.is_absolute() and (
            exe := shutil.which(str(path.expanduser().resolve()), mode=0)
        ):
            return exe
        if name.lower().endswith(".exe"):
            return resolve(name[:-4], checked)
        if sys.platform.startswith("win") and "." not in path.stem:
            return resolve(f"{name}.exe", checked)
        return None

    exe = resolve(exe_name, set())
    if exe is None:
        raise FileNotFoundError(f"The program {exe_name} does not exist or is not executable.")
    return str(exe)


class ZoneBudget6:
    """A zbud6 run: its name, folder, program and files, as FloPy's ``ZoneBudget6``.

    ``load`` (reading a zbud6 name file) and ``export`` (NetCDF) are not built yet.
    """

    def __init__(self, name="zonebud", model_ws=os.curdir, exe_name="zbud6", extension=".zbnam"):
        self._name = name
        self._zon = None
        self._grb = None
        self._bud = None
        self._model_ws = model_ws
        self._exe_name = exe_name
        if not extension.startswith("."):
            extension = "." + extension
        self._extension = extension
        self.zbnam_packages = {"zon": ZoneFile6, "bud": CellBudgetFile, "grb": MfGrdFile}
        self.package_dict = {}
        self._recarray = None
        self._table = None

    def __setattr__(self, key, value):
        if key in {"zon", "bud", "grb", "cbc"}:
            self.add_package(key, value)
            return
        elif key == "model_ws":
            raise AttributeError("please use change_model_ws() method")
        elif key == "name":
            self.change_model_name(value)
        super().__setattr__(key, value)

    def __getattr__(self, item):
        if item in {"zon", "bud", "grb", "name", "model_ws"}:
            item = f"_{item}"
        return super().__getattribute__(item)

    def add_package(self, pkg_name, pkg):
        """Add the zones (``zon``), budget file (``bud`` or ``cbc``) or grid file (``grb``),
        as an object or a file name. Reading a zone file by name is not built yet."""
        pkg_name = pkg_name.lower()
        if pkg_name not in self.zbnam_packages:
            if pkg_name == "cbc":
                pkg_name = "bud"
            else:
                raise KeyError(f"{pkg_name} package is not valid for zonebudget")
        if isinstance(pkg, str):
            if os.path.exists(os.path.join(self._model_ws, pkg)):
                pkg = os.path.join(self._model_ws, pkg)
            func = self.zbnam_packages[pkg_name]
            if pkg_name in {"bud", "grb"}:
                pkg = func(pkg, precision="double")
            else:
                pkg = func.load(pkg, self)
        pkg_name = f"_{pkg_name}"
        setattr(self, pkg_name, pkg)
        if pkg is not None:
            self.package_dict[pkg_name[1:]] = pkg

    def change_model_ws(self, model_ws):
        """Write and run in another folder."""
        self._model_ws = model_ws

    def change_model_name(self, name):
        """Rename the zbud6 files; the zone file keeps its extension."""
        self._name = name
        if self._zon is not None:
            self._zon.filename = f"{name}.{self._zon.filename.split('.')[-1]}"

    def write_input(self, line_length=20):
        """Write the zone file and the zbud6 name file in ``model_ws``."""
        entries, zones = [], None
        for pkg_nam, pkg in self.package_dict.items():
            entries.append((pkg_nam, str(pkg.filename)))
            if pkg_nam == "zon":
                zones = pkg._zones()
        _flors.zonbud_write_input(
            self._name, str(self._model_ws), self._extension, entries, zones, line_length
        )

    def run_model(self, exe_name=None, nam_file=None, silent=False):
        """Run zbud6 in ``model_ws``; returns (success, []) as FloPy does."""
        if exe_name is None:
            exe_name = self._exe_name
        if nam_file is None:
            nam_file = os.path.join(self._name + self._extension)
        exe = _resolve_exe(exe_name)
        success, lines = _flors.zonbud_run(exe, str(nam_file), str(self._model_ws), True)
        # Printed here, not by Rust, so the lines go to sys.stdout as FloPy's do.
        if not silent:
            for line in lines:
                print(line)
        return success, []

    def _zonenames(self):
        return self._zon._zonenamedict

    def get_budget(self, f=None, names=None, zones=None, net=False, pivot=False):
        """zbud6's budget as FloPy's record array: terms ``names``, zones ``zones``, IN
        minus OUT when ``net``, one row per zone and time when ``pivot``."""
        aliases = None
        if self._zon is not None:
            aliases = self._zon.aliases
        if f is None and self._table is None:
            f = os.path.join(self._model_ws, f"{self._name}.csv")
        if f is not None:
            pairs = [(int(k), str(v)) for k, v in (aliases or {}).items()]
            self._table = _flors.ZoneBudgetTable(str(f), pairs)
            self._recarray = records(*self._table.columns())
        zonenamedict = self._zonenames()
        if isinstance(names, str):
            names = [names]
        if isinstance(zones, (str, int)):
            zones = [zones]
        if zones is not None:
            for idx, z in enumerate(zones):
                if isinstance(z, int):
                    zones[idx] = zonenamedict[z]
        base, fields, keep = self._table.select(
            list(zonenamedict.items()), names=names, zones=zones, net=net
        )
        table = self._recarray if not net else records(*base)
        standard = ["totim", "time_step", "stress_period", "name"]
        if "totim" not in table.dtype.names:
            standard.pop(0)
        recarray = table[standard + fields][np.asarray(keep, dtype=bool)]
        if pivot:
            recarray = pivot_recarray(recarray)
        return recarray

    def get_dataframes(
        self,
        start_datetime=None,
        timeunit="D",
        index_key="totim",
        names=None,
        zones=None,
        net=False,
        pivot=False,
    ):
        """The budget as a pandas DataFrame, as FloPy's ``get_dataframes``."""
        recarray = self.get_budget(names=names, zones=zones, net=net, pivot=pivot)
        return recarray_to_dataframe(
            recarray,
            self._zon._zonenamedict,
            start_datetime=start_datetime,
            timeunit=timeunit,
            index_key=index_key,
            zones=zones,
            pivot=pivot,
        )

    def get_volumetric_budget(self, modeltime, recarray=None, extrapolate_kper=False):
        """Volumes from the fluxes, as FloPy's ``get_volumetric_budget``; ``modeltime``
        needs ``nstp``, ``perlen`` and ``totim``."""
        if recarray is None:
            recarray = self.get_budget(pivot=True)
        return volumetric_flux(recarray, modeltime, extrapolate_kper)

    @staticmethod
    def load(nam_file, model_ws=os.curdir):
        """Not built yet: reading a zbud6 name file."""
        raise NotImplementedError("ZoneBudget6.load is not built yet in flors")


class ZoneFile6:
    """Zones for zbud6, as FloPy's ``ZoneFile6``. ``layered = True`` writes IZONE LAYERED
    with one array per layer, which FloPy does not write; zbud6 reads both."""

    def __init__(self, model, izone, extension=".zon", aliases=None):
        self.izone = izone
        if not extension.startswith("."):
            extension = "." + extension
        self._extension = extension
        self._parent = model
        self._parent.add_package("zon", self)
        self.filename = self._parent.name + extension
        self.aliases = aliases
        self.layered = False
        self.allzones = [int(z) for z in np.unique(izone) if z != 0]
        self._zonenamedict = {z: f"ZONE_{z}" for z in self.allzones}
        if aliases is not None:
            if not isinstance(aliases, dict):
                raise TypeError("aliases parameter must be a dictionary")
            pop_list = []
            for zn, alias in aliases.items():
                if zn in self._zonenamedict:
                    self._zonenamedict[zn] = "_".join(alias.split())
                    self.aliases[zn] = "_".join(alias.split())
                else:
                    pop_list.append(zn)
                    print(f"warning: zone number {zn} not found")
            for p in pop_list:
                aliases.pop(p)

    @property
    def ncells(self):
        """Number of cells: the size of the zone array."""
        return self.izone.size

    def _zones(self):
        a = np.asarray(self.izone)
        if a.dtype.kind not in "iub":
            raise ValueError(f"Unknown format code 'd' for zones of dtype {a.dtype}")
        return [int(v) for v in a.ravel()], list(a.shape), bool(self.layered)

    def write_input(self, f=None, line_length=20):
        """Write the zone file, ``line_length`` values per line."""
        if f is None:
            f = os.path.join(self._parent.model_ws, self.filename)
        _flors.zonbud_write_zone(str(f), self._zones(), line_length)

    @staticmethod
    def load(f, model):
        """Not built yet: reading a zone file."""
        raise NotImplementedError("ZoneFile6.load is not built yet in flors")
