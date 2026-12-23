"""flors: MODFLOW 6 with a FloPy-like API and Rust inside.

The classes keep FloPy's names, arguments and array shapes, so a FloPy script for MODFLOW 6
switches by changing its imports. What is not wrapped yet is listed in the README.
"""

from ._aliases import install as _install
from ._budgetfile import CellBudgetFile
from ._build_model import install as _build_install
from ._flors import __version__
from ._grdfile import MfGrdFile
from ._grids import StructuredGrid
from ._grids_poly import UnstructuredGrid, VertexGrid
from ._headfile import HeadFile, UcnFile
from ._intersect import GridIntersect
from ._sim import MFModel, MFSimulation, Simulation
from ._textfiles import CsvFile, Mf6ListBudget, Mf6Obs
from ._zonbud import ZoneBudget6, ZoneFile6

ListBudget = Mf6ListBudget
ObsFile = Mf6Obs
_aliases = _install(__name__)
mf6, utils, discretization = _aliases["mf6"], _aliases["utils"], _aliases["discretization"]
_build_install(mf6)

__all__ = [
    "CellBudgetFile",
    "CsvFile",
    "GridIntersect",
    "HeadFile",
    "ListBudget",
    "MFModel",
    "MFSimulation",
    "Mf6ListBudget",
    "Mf6Obs",
    "MfGrdFile",
    "ObsFile",
    "Simulation",
    "StructuredGrid",
    "UcnFile",
    "UnstructuredGrid",
    "VertexGrid",
    "ZoneBudget6",
    "ZoneFile6",
    "__version__",
    "discretization",
    "mf6",
    "utils",
]
