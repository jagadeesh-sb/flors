"""Model grids from a binary grid file, built the way FloPy's ``MfGrdFile.modelgrid`` does."""

import numpy as np

from ._grids import StructuredGrid
from ._grids_poly import UnstructuredGrid, VertexGrid


def grid_from_grb(grb):
    """The flors grid described by an ``MfGrdFile``."""
    place = {"idomain": grb.idomain, "xoff": grb.xorigin, "yoff": grb.yorigin}
    place["angrot"] = grb.angrot
    if grb.grid_type == "DIS":
        nlay, nrow, ncol = grb.nlay, grb.nrow, grb.ncol
        top = grb.top.reshape((nrow, ncol))
        botm = grb.bot.reshape((nlay, nrow, ncol))
        return StructuredGrid(grb.delc, grb.delr, top, botm, **place)
    if grb.grid_type == "DISV":
        vertices, cell2d = grb.cell2d
        botm = grb.bot.reshape((grb.nlay, grb.ncpl))
        return VertexGrid(vertices, cell2d, np.ravel(grb.top), botm, **place)
    centres = grb.cellcenters
    return UnstructuredGrid(
        vertices=grb.verts,
        iverts=grb.iverts,
        xcenters=centres[:, 0],
        ycenters=centres[:, 1],
        top=grb.top,
        botm=grb.bot,
        **place,
    )
