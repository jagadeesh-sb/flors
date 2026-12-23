"""FloPy's module paths under flors: a script that says ``import flors as flopy`` must find
every name it used from FloPy for the parts flors wraps."""

import importlib

import flors
import pytest

PATHS = {
    "mf6": ["MFSimulation", "MFModel"],
    "mf6.utils": ["MfGrdFile"],
    "utils": ["CellBudgetFile", "GridIntersect", "HeadFile", "Mf6ListBudget", "Mf6Obs", "UcnFile"],
    "utils.gridintersect": ["GridIntersect"],
    "utils.observationfile": ["CsvFile", "Mf6Obs"],
    "utils.binaryfile": ["CellBudgetFile", "HeadFile", "UcnFile"],
    "utils.mflistfile": ["Mf6ListBudget"],
    "discretization": ["StructuredGrid", "UnstructuredGrid", "VertexGrid"],
    "discretization.structuredgrid": ["StructuredGrid"],
    "discretization.vertexgrid": ["VertexGrid"],
    "discretization.unstructuredgrid": ["UnstructuredGrid"],
}


@pytest.mark.parametrize("path", list(PATHS))
def test_flopy_paths_resolve_to_flors_classes(path):
    flopy = importlib.import_module("flopy")
    mod = importlib.import_module(f"flors.{path}")
    for name in PATHS[path]:
        ours, theirs = getattr(mod, name), getattr(importlib.import_module(f"flopy.{path}"), name)
        assert ours.__module__.startswith("flors.")
        assert ours.__name__ == theirs.__name__
    assert flopy is not flors


def test_attribute_paths_match_import_paths():
    assert flors.mf6.utils.MfGrdFile is flors.MfGrdFile
    assert flors.utils.HeadFile is flors.HeadFile
    assert flors.discretization.VertexGrid is flors.VertexGrid
    assert flors.mf6.MFSimulation is flors.MFSimulation


def test_planted_missing_name_is_caught():
    """A name FloPy has there but flors does not serve must fail the lookup."""
    with pytest.raises(AttributeError):
        flors.utils.ZoneBudget  # noqa: B018


def test_binaryfile_module_imports_as_in_mf6_examples():
    """``import flopy.utils.binaryfile as bf`` is the usual idiom in MODFLOW 6 scripts."""
    bf = importlib.import_module("flors.utils.binaryfile")
    assert bf.HeadFile is flors.HeadFile
    assert flors.utils.binaryfile is bf
