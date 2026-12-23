"""FloPy's module paths (``flopy.mf6.MFSimulation``, ``flopy.utils.HeadFile``, ...) under
flors, so ``import flors as flopy`` leaves the rest of a script alone."""

import sys
import types

from ._budgetfile import CellBudgetFile
from ._grdfile import MfGrdFile
from ._grids import StructuredGrid
from ._grids_poly import UnstructuredGrid, VertexGrid
from ._headfile import HeadFile, UcnFile
from ._intersect import GridIntersect
from ._sim import MFModel, MFSimulation
from ._textfiles import CsvFile, Mf6ListBudget, Mf6Obs
from ._zonbud import ZoneBudget6, ZoneFile6

_LAYOUT = {
    "mf6": {"MFSimulation": MFSimulation, "MFModel": MFModel},
    "mf6.utils": {"MfGrdFile": MfGrdFile},
    "utils": {
        "CellBudgetFile": CellBudgetFile,
        "CsvFile": CsvFile,
        "GridIntersect": GridIntersect,
        "HeadFile": HeadFile,
        "Mf6ListBudget": Mf6ListBudget,
        "Mf6Obs": Mf6Obs,
        "UcnFile": UcnFile,
        "ZoneBudget6": ZoneBudget6,
        "ZoneFile6": ZoneFile6,
    },
    "utils.zonbud": {"ZoneBudget6": ZoneBudget6, "ZoneFile6": ZoneFile6},
    "utils.gridintersect": {"GridIntersect": GridIntersect},
    "utils.observationfile": {"CsvFile": CsvFile, "Mf6Obs": Mf6Obs},
    "utils.binaryfile": {
        "CellBudgetFile": CellBudgetFile,
        "HeadFile": HeadFile,
        "UcnFile": UcnFile,
    },
    "utils.mflistfile": {"Mf6ListBudget": Mf6ListBudget},
    "discretization": {
        "StructuredGrid": StructuredGrid,
        "UnstructuredGrid": UnstructuredGrid,
        "VertexGrid": VertexGrid,
    },
    "discretization.structuredgrid": {"StructuredGrid": StructuredGrid},
    "discretization.vertexgrid": {"VertexGrid": VertexGrid},
    "discretization.unstructuredgrid": {"UnstructuredGrid": UnstructuredGrid},
}


def install(package):
    """Register the alias modules under ``package`` (the name ``flors``)."""
    made = {}
    for path, names in _LAYOUT.items():
        full = f"{package}.{path}"
        mod = types.ModuleType(full, f"FloPy's {path} names, served by flors.")
        mod.__dict__.update(names)
        mod.__all__ = sorted(names)
        sys.modules[full] = mod
        made[path] = mod
        parent, _, leaf = path.rpartition(".")
        if parent:
            setattr(made[parent], leaf, mod)
    return made
