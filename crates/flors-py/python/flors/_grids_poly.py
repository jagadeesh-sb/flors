"""FloPy's ``VertexGrid`` and ``UnstructuredGrid`` on the flors grids."""

import numpy as np

from . import _flors
from ._grids import Grid


def _poly_vertices(grid):
    """Per-cell world corners. FloPy keeps them as lists, but converts each cell to an array
    when it has to move or rotate the grid, so the type follows that."""
    xv, yv = grid._g.xyvertices()
    if grid._has_ref:
        return [np.array(v) for v in xv], [np.array(v) for v in yv]
    return xv, yv


def _vertex_xy(vertices):
    """[[number, x, y], ...] rows to (x, y) pairs in vertex-number order."""
    rows = sorted((int(v[0]), float(v[1]), float(v[2])) for v in vertices)
    return [(x, y) for _, x, y in rows]


class VertexGrid(Grid):
    """Layers of identical polygon cells, as ``flopy.discretization.VertexGrid``."""

    grid_type = "vertex"

    def __init__(
        self,
        vertices=None,
        cell2d=None,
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
        ncpl=None,
        cell1d=None,
        **kwargs,
    ):
        if cell1d is not None:
            raise NotImplementedError("flors builds vertex grids from cell2d only")
        self._vertex_rows = [list(v) for v in vertices]
        self._cell2d = [list(c) for c in cell2d]
        n = len(self._cell2d)
        # A mesh built only for intersection has no elevations; flat zeros stand in, as
        # StructuredGrid already does.
        top = np.zeros(n) if top is None else top
        botm = np.zeros((nlay or 1, n)) if botm is None else botm
        botm = np.reshape(botm, (-1, n))
        super().__init__(np.ravel(top), botm, idomain, xoff, yoff, angrot)
        rows = [(float(c[1]), float(c[2]), [int(v) for v in c[4 : 4 + int(c[3])]]) for c in cell2d]
        ido = None if idomain is None else np.ravel(idomain).astype(np.int64).tolist()
        self._g = _flors.VertexGrid(
            _vertex_xy(vertices),
            rows,
            self._top.tolist(),
            self._botm.ravel().tolist(),
            ido,
            self._xoff,
            self._yoff,
            self._angrot,
        )

    @property
    def ncpl(self):
        """Cells per layer."""
        return len(self._cell2d)

    @property
    def nnodes(self):
        """Cells in the grid."""
        return self.nlay * self.ncpl

    @property
    def nvert(self):
        """Number of vertices."""
        return len(self._vertex_rows)

    @property
    def shape(self):
        """(nlay, ncpl)."""
        return self.nlay, self.ncpl

    @property
    def cell2d(self):
        """The CELL2D rows as given."""
        return [list(c) for c in self._cell2d]

    @property
    def iverts(self):
        """Vertex numbers of every cell."""
        return [list(c)[4:] for c in self._cell2d]

    @property
    def verts(self):
        """(nvert, 2) world vertices."""
        return np.column_stack(self._g.verts())

    @property
    def top_botm(self):
        """Top then every layer bottom, (nlay + 1, ncpl)."""
        return np.concatenate((self._top[np.newaxis], self._botm), axis=0)

    @property
    def cell_thickness(self):
        """Thickness of every cell, (nlay, ncpl)."""
        return np.array(self._g.cell_thickness()).reshape(self.shape)

    @property
    def zcellcenters(self):
        """Mid-cell elevation, (nlay, ncpl)."""
        return np.array(self._g.zcellcenters()).reshape(self.shape)

    def _centres(self):
        return tuple(np.array(v) for v in self._g.xycellcenters())

    def _vertices(self):
        return _poly_vertices(self)

    def get_cell_vertices(self, cellid=None, node=None):
        """World corners of one cell2d entry (or of the cell holding ``node``)."""
        c = int(node) % self.ncpl if node is not None else cellid
        c = c[-1] if isinstance(c, tuple) else int(c)
        xv, yv = self._vertices()
        return list(zip(xv[c], yv[c]))

    def get_node(self, cellids):
        """Zero-based node numbers of (layer, cell2d) tuples."""
        cells = [cellids] if isinstance(cellids, tuple) else cellids
        return [int(k) * self.ncpl + int(c) for k, c in cells]

    def _intersect_one(self, x, y, z, local, forgive):
        hit = self._g.intersect(x, y, local)
        if hit is None:
            self._outside(forgive, x, y)
            return np.nan if z is None else (np.nan, np.nan)
        if z is None:
            return hit
        tb = self.top_botm
        for k in range(self.nlay):
            if tb[k, hit] >= z >= tb[k + 1, hit]:
                return k, hit
        return (np.nan, np.nan) if forgive else (-1, hit)


class UnstructuredGrid(Grid):
    """Cells numbered one by one, as ``flopy.discretization.UnstructuredGrid``."""

    grid_type = "unstructured"

    def __init__(
        self,
        vertices=None,
        iverts=None,
        xcenters=None,
        ycenters=None,
        top=None,
        botm=None,
        idomain=None,
        lenuni=None,
        ncpl=None,
        crs=None,
        prjfile=None,
        xoff=0.0,
        yoff=0.0,
        angrot=0.0,
        iac=None,
        ja=None,
        ihc=None,
        cell2d=None,
        **kwargs,
    ):
        if cell2d is not None:
            iverts = [list(c)[4 : 4 + int(c[3])] for c in cell2d]
            xcenters = [c[1] for c in cell2d]
            ycenters = [c[2] for c in cell2d]
        nodes = len(iverts) if ncpl is None else int(np.sum(ncpl))
        top = np.zeros(nodes) if top is None else top
        botm = np.zeros(nodes) if botm is None else botm
        super().__init__(np.ravel(top), np.ravel(botm), idomain, xoff, yoff, angrot)
        self._vertex_rows = [list(v) for v in vertices]
        self._iverts = [[int(v) for v in iv if v is not None] for iv in iverts]
        self._xc = np.asarray(xcenters, dtype=float)
        self._yc = np.asarray(ycenters, dtype=float)
        ncpl = [len(self._iverts)] if ncpl is None else np.atleast_1d(ncpl)
        self._ncpl = np.array(ncpl, dtype=int)
        self._iac, self._ja, self._ihc = iac, ja, ihc
        rows = [(float(x), float(y), iv) for x, y, iv in zip(self._xc, self._yc, self._iverts)]
        conn = None
        if iac is not None:
            conn = (
                [int(v) for v in iac],
                [int(v) for v in ja],
                [int(v) for v in ihc],
            )
        self._g = _flors.UnstructuredGrid(
            _vertex_xy(vertices),
            rows,
            self._top.tolist(),
            self._botm.tolist(),
            [int(n) for n in self._ncpl],
            conn,
            self._xoff,
            self._yoff,
            self._angrot,
        )

    @property
    def nlay(self):
        """Number of layers (length of ``ncpl``)."""
        return len(self._ncpl)

    @property
    def ncpl(self):
        """Cells in each layer."""
        return self._ncpl.copy()

    @property
    def nnodes(self):
        """Cells in the grid."""
        return self._ncpl.sum()

    @property
    def nvert(self):
        """Number of vertices."""
        return len(self._vertex_rows)

    @property
    def shape(self):
        """(nnodes,)."""
        return (self.nnodes,)

    @property
    def grid_varies_by_layer(self):
        """True when each node has its own vertex list."""
        return self._g.grid_varies_by_layer

    @property
    def iverts(self):
        """Vertex numbers of every cell2d entry."""
        return [list(iv) for iv in self._iverts]

    @property
    def verts(self):
        """(nvert, 2) world vertices."""
        x, y = self.get_coords(*np.array(_vertex_xy(self._vertex_rows)).T)
        return np.array(list(zip(x, y)))

    @property
    def iac(self):
        """Connections per node, as given."""
        return self._iac

    @property
    def ja(self):
        """Connected node numbers, as given."""
        return self._ja

    @property
    def ihc(self):
        """Horizontal-connection flags, as given."""
        return self._ihc

    @property
    def top_botm(self):
        """Top and bottom of every node, (2, nnodes)."""
        return np.concatenate((self._top[np.newaxis], self._botm[np.newaxis]), axis=0)

    @property
    def cell_thickness(self):
        """Thickness of every node."""
        return np.array(self._g.cell_thickness())

    @property
    def zcellcenters(self):
        """Mid-cell elevation, as FloPy's one-element list holding the node array."""
        return [np.array(self._g.zcellcenters())]

    def _centres(self):
        return tuple(np.array(v) for v in self._g.xycellcenters())

    def _vertices(self):
        return _poly_vertices(self)

    def get_layer_node_range(self, layer):
        """First node and one past the last node of a layer."""
        return self._g.get_layer_node_range(layer)

    def get_cell_vertices(self, cellid=None, node=None):
        """World corners of one cell2d entry."""
        c = int(node if node is not None else cellid)
        xv, yv = self._vertices()
        return list(zip(xv[c], yv[c]))

    def _intersect_one(self, x, y, z, local, forgive):
        if z is None:
            hit = self._g.intersect(x, y, local)
        else:
            if local:
                x, y = self.get_coords(x, y)
            hit = self._g.intersect_z(x, y, float(z))
        if hit is None:
            if not forgive:
                raise ValueError(f"point ({x}, {y}) is outside of the model area")
            return np.nan
        return hit
