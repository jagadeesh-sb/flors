"""flors: MODFLOW 6 with a FloPy-like API and Rust inside.

The classes keep FloPy's names, arguments and array shapes, so a FloPy script for MODFLOW 6
switches by changing its imports. What is not wrapped yet is listed in the README.
"""

from ._budgetfile import CellBudgetFile
from ._flors import __version__
from ._grdfile import MfGrdFile
from ._headfile import HeadFile, UcnFile
from ._textfiles import CsvFile, Mf6ListBudget, Mf6Obs

ListBudget = Mf6ListBudget
ObsFile = Mf6Obs

__all__ = [
    "CellBudgetFile",
    "CsvFile",
    "HeadFile",
    "ListBudget",
    "Mf6ListBudget",
    "Mf6Obs",
    "MfGrdFile",
    "ObsFile",
    "UcnFile",
    "__version__",
]
