"""flors: MODFLOW 6 with a FloPy-like API and Rust inside.

The classes keep FloPy's names, arguments and array shapes, so a FloPy script for MODFLOW 6
switches by changing its imports. What is not wrapped yet is listed in the README.
"""

from ._budgetfile import CellBudgetFile
from ._flors import __version__
from ._grdfile import MfGrdFile
from ._grids import StructuredGrid
from ._grids_poly import UnstructuredGrid, VertexGrid
from ._headfile import HeadFile, UcnFile
from ._intersect import GridIntersect
from ._sim import MFModel, MFSimulation, Simulation
from ._textfiles import CsvFile, Mf6ListBudget, Mf6Obs

ListBudget = Mf6ListBudget
ObsFile = Mf6Obs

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
    "__version__",
]
