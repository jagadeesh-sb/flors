"""FloPy's ``MfGrdFile`` on the flors reader: same properties, types and shapes."""

import numpy as np

from . import _flors

_DTYPES = {"INTEGER": np.int32, "DOUBLE": np.float64, "SINGLE": np.float32, "CHARACTER": str}


class MfGrdFile:
    """A MODFLOW 6 binary grid file (``.grb``), as ``flopy.mf6.utils.MfGrdFile``."""

    def __init__(self, filename, precision="double", verbose=False):
        self.filename = filename
        self.precision = precision
        self.verbose = verbose
        g = _flors.GrbFile(str(filename))
        self._grid_type = g.grid_type
        self._version = g.version
        self._recordkeys, self._recorddict, self._datadict = [], {}, {}
        for key, dtype, ndim, shape, value in g.entries():
            dt = _DTYPES[dtype]
            self._recordkeys.append(key)
            self._recorddict[key] = (dt, ndim, tuple(shape) if ndim > 0 else (0,))
            if dt is np.float32 and ndim > 0:
                value = value.astype(np.float32)
            elif ndim == 0 and dt is not str:
                value = dt(value)
            self._datadict[key] = value
        self._modelgrid = None
        self._ia = self._datadict["IA"] - 1
        self._ja = self._datadict["JA"] - 1

    def _get(self, key):
        return self._datadict.get(key)

    @property
    def version(self):
        """Grid file version (2 when a CRS is stored)."""
        return self._version

    @property
    def grid_type(self):
        """DIS, DISV, DISU, DIS2D, DISV2D or DISV1D."""
        return self._grid_type

    @property
    def nlay(self):
        """Layers; None for DISU."""
        return self._get("NLAY")

    @property
    def nrow(self):
        """Rows; None except for DIS."""
        return self._get("NROW")

    @property
    def ncol(self):
        """Columns; None except for DIS."""
        return self._get("NCOL")

    @property
    def ncpl(self):
        """Cells per layer; None except for DISV."""
        return self._get("NCPL")

    @property
    def ncells(self):
        """Number of cells (NODES for DISU)."""
        v = self._get("NCELLS")
        return self._get("NODES") if v is None else v

    @property
    def nodes(self):
        """Number of cells."""
        return self.ncells

    @property
    def shape(self):
        """(nlay, nrow, ncol), (nlay, ncpl) or (nodes,), by grid type."""
        return {
            "DIS": lambda: (self.nlay, self.nrow, self.ncol),
            "DIS2D": lambda: (self.nrow, self.ncol),
            "DISV": lambda: (self.nlay, self.ncpl),
            "DISV2D": lambda: (self.ncells,),
            "DISV1D": lambda: (self.ncells,),
            "DISU": lambda: (self.nodes,),
        }.get(self._grid_type, lambda: None)()

    @property
    def xorigin(self):
        """x of the lower-left corner."""
        return self._get("XORIGIN")

    @property
    def yorigin(self):
        """y of the lower-left corner."""
        return self._get("YORIGIN")

    @property
    def angrot(self):
        """Rotation in degrees."""
        return self._get("ANGROT")

    @property
    def idomain(self):
        """IDOMAIN of every cell."""
        return self._get("IDOMAIN")

    @property
    def delr(self):
        """Column widths (DIS)."""
        return self._get("DELR")

    @property
    def delc(self):
        """Row heights (DIS)."""
        return self._get("DELC")

    @property
    def top(self):
        """Cell tops."""
        return self._get("TOP")

    @property
    def bot(self):
        """Cell bottoms (BOTM, or BOT for DISU)."""
        v = self._get("BOTM")
        return self._get("BOT") if v is None else v

    @property
    def nja(self):
        """Entries in JA."""
        return self._datadict["NJA"]

    @property
    def ia(self):
        """Zero-based IA."""
        return np.array(self._ia, dtype=int)

    @property
    def ja(self):
        """Zero-based JA."""
        return self._ja

    @property
    def iavert(self):
        """Zero-based IAVERT, or None."""
        v = self._get("IAVERT")
        return None if v is None else v - 1

    @property
    def javert(self):
        """Zero-based JAVERT, or None."""
        v = self._get("JAVERT")
        return None if v is None else v - 1

    @property
    def iverts(self):
        """Vertex numbers of each cell, first vertex repeated last, or None."""
        ia, ja = self.iavert, self.javert
        if ia is None:
            return None
        return [ja[ia[i] : ia[i + 1]].tolist() for i in range(ia.shape[0] - 1)]

    @property
    def verts(self):
        """(nvert, 2) vertex array; for DISU a list of [number, x, y] rows, as FloPy."""
        v = self._get("VERTICES")
        if v is None:
            return None
        v = v.reshape(self._recorddict["VERTICES"][2])
        if self._grid_type == "DISU":
            return [[i, v[i, 0], v[i, 1]] for i in range(v.shape[0])]
        return v

    @property
    def cellcenters(self):
        """(ncells, 2) cell centres, or None."""
        x = self._get("CELLX")
        return None if x is None else np.column_stack((x, self._get("CELLY")))

    @property
    def cell2d(self):
        """(vertices, cell2d) lists for vertex grids, (None, None) otherwise."""
        if self._grid_type not in ("DISV", "DISV2D", "DISV1D"):
            return None, None
        iverts, vc = self.iverts, self.cellcenters
        vertices = [[i] + list(v) for i, v in enumerate(self.verts)]
        cell2d = [[i] + list(vc[i]) + [len(v) - 1] + v[:-1] for i, v in enumerate(iverts)]
        return vertices, cell2d

    @property
    def crs(self):
        """The CRS text of a version 2 file, or None."""
        return self._get("CRS")

    @property
    def modelgrid(self):
        """The grid as a flors StructuredGrid, VertexGrid or UnstructuredGrid."""
        if self._modelgrid is None:
            from ._modelgrid import grid_from_grb

            self._modelgrid = grid_from_grb(self)
        return self._modelgrid
