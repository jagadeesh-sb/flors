"""FloPy's ``Grid`` base behaviour and ``StructuredGrid`` on the flors grids."""

import numpy as np

from . import _flors


def _as_float(v):
    return float(np.nan) if v is None else v


class Grid:
    """What every flors grid shares: placement in the world, elevations and lookups."""

    grid_type = None

    def __init__(self, top, botm, idomain, xoff, yoff, angrot):
        self._top = np.asarray(top, dtype=float)
        self._botm = np.asarray(botm, dtype=float)
        self._idomain = None if idomain is None else np.asarray(idomain)
        # Kept as given (FloPy hands numpy scalars from a grid file back unchanged).
        self._xoff = 0.0 if xoff is None else xoff
        self._yoff = 0.0 if yoff is None else yoff
        self._angrot = 0.0 if angrot is None else angrot

    @property
    def _has_ref(self):
        return self._xoff != 0.0 or self._yoff != 0.0 or self._angrot != 0.0

    @property
    def xoffset(self):
        """x of the model origin in the world."""
        return self._xoff

    @property
    def yoffset(self):
        """y of the model origin in the world."""
        return self._yoff

    @property
    def angrot(self):
        """Rotation in degrees, counterclockwise."""
        return self._angrot

    @property
    def angrot_radians(self):
        """Rotation in radians."""
        return self._angrot * np.pi / 180.0

    @property
    def top(self):
        """Top elevation of the first layer."""
        return self._top.copy()

    @property
    def botm(self):
        """Bottom elevation of every cell."""
        return self._botm.copy()

    @property
    def idomain(self):
        """IDOMAIN, or None when the grid was built without one."""
        return None if self._idomain is None else self._idomain.copy()

    @property
    def nlay(self):
        """Number of layers."""
        return self._botm.shape[0]

    def _coords(self, x, y, inverse):
        scalar = np.isscalar(x)
        xs, ys = np.atleast_1d(x).astype(float), np.atleast_1d(y).astype(float)
        cx, cy = _flors.georef_coords(
            self._xoff, self._yoff, self._angrot, xs.ravel().tolist(), ys.ravel().tolist(), inverse
        )
        if scalar:
            return np.float64(cx[0]), np.float64(cy[0])
        return np.array(cx).reshape(xs.shape), np.array(cy).reshape(ys.shape)

    def get_coords(self, x, y):
        """Model coordinates to world coordinates."""
        return self._coords(x, y, False)

    def get_local_coords(self, x, y):
        """World coordinates to model coordinates."""
        return self._coords(x, y, True)

    @property
    def xcellcenters(self):
        """World x of every cell centre."""
        return self._centres()[0]

    @property
    def ycellcenters(self):
        """World y of every cell centre."""
        return self._centres()[1]

    @property
    def xyzcellcenters(self):
        """[x, y, z] of every cell centre."""
        x, y = self._centres()
        return [x, y, self.zcellcenters]

    @property
    def xvertices(self):
        """World x of the cell corners."""
        return self._vertices()[0]

    @property
    def yvertices(self):
        """World y of the cell corners."""
        return self._vertices()[1]

    @property
    def extent(self):
        """(xmin, xmax, ymin, ymax) of the world corners."""
        return tuple(np.float64(v) for v in self._g.extent())

    @property
    def area(self):
        """Plan area of every cell of one layer."""
        return np.array(self._g.area())

    def intersect(self, x, y, z=None, local=False, forgive=False):
        """The cell holding each point, FloPy's return types for scalars and arrays."""
        if np.isscalar(x) and np.isscalar(y) and (z is None or np.isscalar(z)):
            return self._intersect_one(float(x), float(y), z, local, forgive)
        xs, ys = np.atleast_1d(x), np.atleast_1d(y)
        if len(xs) != len(ys):
            raise ValueError("x and y must have the same length")
        zs = [None] * len(xs) if z is None else np.atleast_1d(z)
        if len(zs) != len(xs):
            raise ValueError("z must have the same length as x and y")
        hits = [
            self._intersect_one(float(a), float(b), c, local, forgive)
            for a, b, c in zip(xs, ys, zs)
        ]
        if isinstance(hits[0], tuple):
            cols = [np.array([_as_float(h) for h in c], dtype=float) for c in zip(*hits)]
            ok = np.all([~np.isnan(c) for c in cols])
            return tuple(c.astype(int) if ok else c for c in cols)
        col = np.array([_as_float(h) for h in hits], dtype=float)
        return col.astype(int) if not np.isnan(col).any() else col

    @staticmethod
    def _outside(forgive, x, y):
        if not forgive:
            raise ValueError(f"x, y point given is outside of the model area: ({x}, {y})")


class StructuredGrid(Grid):
    """Rows and columns of rectangular cells, as ``flopy.discretization.StructuredGrid``."""

    grid_type = "structured"

    def __init__(
        self,
        delc=None,
        delr=None,
        top=None,
        botm=None,
        idomain=None,
        lenuni=None,
        crs=None,
        prjfile=None,
        xoff=0.0,
        yoff=0.0,
        angrot=0.0,
        nlay=None,
        nrow=None,
        ncol=None,
        laycbd=None,
        **kwargs,
    ):
        self._delr = np.asarray(delr, dtype=float)
        self._delc = np.asarray(delc, dtype=float)
        nrow, ncol = len(self._delc), len(self._delr)
        top = np.zeros((nrow, ncol)) if top is None else np.reshape(top, (nrow, ncol))
        if botm is None:
            botm = np.zeros((nlay or 1, nrow, ncol))
        botm = np.reshape(botm, (-1, nrow, ncol))
        super().__init__(top, botm, idomain, xoff, yoff, angrot)
        ido = None if idomain is None else np.ravel(idomain).astype(np.int64).tolist()
        self._g = _flors.StructuredGrid(
            self._delr.tolist(),
            self._delc.tolist(),
            self._top.ravel().tolist(),
            self._botm.ravel().tolist(),
            ido,
            self._xoff,
            self._yoff,
            self._angrot,
        )

    @property
    def nrow(self):
        """Number of rows."""
        return len(self._delc)

    @property
    def ncol(self):
        """Number of columns."""
        return len(self._delr)

    @property
    def ncpl(self):
        """Cells per layer."""
        return self.nrow * self.ncol

    @property
    def nnodes(self):
        """Cells in the grid."""
        return self.nlay * self.ncpl

    @property
    def nvert(self):
        """Number of cell corners."""
        return (self.nrow + 1) * (self.ncol + 1)

    @property
    def shape(self):
        """(nlay, nrow, ncol)."""
        return self.nlay, self.nrow, self.ncol

    @property
    def delr(self):
        """Column widths."""
        return self._delr.copy()

    @property
    def delc(self):
        """Row heights."""
        return self._delc.copy()

    @property
    def top_botm(self):
        """Top then every layer bottom, (nlay + 1, nrow, ncol)."""
        return np.concatenate((self._top[np.newaxis], self._botm), axis=0)

    @property
    def cell_thickness(self):
        """Thickness of every cell, (nlay, nrow, ncol)."""
        return np.array(self._g.cell_thickness()).reshape(self.shape)

    @property
    def zcellcenters(self):
        """Mid-cell elevation, (nlay, nrow, ncol)."""
        return np.array(self._g.zcellcenters()).reshape(self.shape)

    @property
    def xyedges(self):
        """[x edges west to east, y edges north to south] in model coordinates."""
        return [np.array(v) for v in self._g.xyedges()]

    @property
    def xycenters(self):
        """[x per column, y per row] of cell centres in model coordinates."""
        return [np.array(v) for v in self._g.xycenters()]

    @property
    def iverts(self):
        """Corner numbers of every cell, counting corners row by row."""
        return [list(v) for v in self._g.iverts()]

    @property
    def verts(self):
        """(nvert, 2) world corners, row by row."""
        x, y = self._vertices()
        return np.column_stack((x.ravel(), y.ravel()))

    def _centres(self):
        x, y = self._g.xycellcenters()
        return (np.array(x).reshape(self.nrow, self.ncol), np.array(y).reshape(self.nrow, -1))

    def _vertices(self):
        x, y = self._g.xyvertices()
        s = (self.nrow + 1, self.ncol + 1)
        return np.array(x).reshape(s), np.array(y).reshape(s)

    def get_cell_vertices(self, *args, **kwargs):
        """Corners of one cell (node, (row, col) or (layer, row, col)): NW, NE, SE, SW."""
        cellid = args[0] if len(args) == 1 else args if args else kwargs.get("cellid")
        if "i" in kwargs:
            cellid = (kwargs["i"], kwargs["j"])
        if np.isscalar(cellid):
            cellid = divmod(int(cellid) % self.ncpl, self.ncol)
        i, j = cellid[-2:]
        x, y = self._vertices()
        return [(x[a, b], y[a, b]) for a, b in ((i, j), (i, j + 1), (i + 1, j + 1), (i + 1, j))]

    def get_lrc(self, nodes):
        """(layer, row, col) of zero-based node numbers."""
        nodes = [nodes] if np.isscalar(nodes) else nodes
        return list(zip(*np.unravel_index(nodes, self.shape)))

    def get_node(self, lrc_list, node2d=False):
        """Zero-based node numbers of (layer, row, col) tuples."""
        cells = [lrc_list] if isinstance(lrc_list, tuple) else lrc_list
        if node2d:
            return list(np.ravel_multi_index(np.array(cells)[:, -2:].T, (self.nrow, self.ncol)))
        return list(np.ravel_multi_index(np.array(cells).T, self.shape))

    def _intersect_one(self, x, y, z, local, forgive):
        hit = self._g.intersect(x, y, local)
        if hit is None:
            self._outside(forgive, x, y)
            return (None, np.nan, np.nan) if z is not None else (np.nan, np.nan)
        row, col = hit
        if z is None:
            return row, col
        tb = self.top_botm
        for k in range(self.nlay):
            if tb[k, row, col] >= z >= tb[k + 1, row, col]:
                return k, row, col
        if not forgive:
            raise ValueError(f"point given is outside the model area: ({x}, {y}, {z})")
        return None, float(row), float(col)
