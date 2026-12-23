"""FloPy's ``GridIntersect`` (shapely method, world coordinates) on the flors intersector."""

import numpy as np

from . import _flors


def _geo(shp, shapetype=None):
    """(type, coordinates) from a shapely geometry, a GeoJSON-like mapping or plain
    coordinates with ``shapetype``."""
    if hasattr(shp, "__geo_interface__"):
        shp = shp.__geo_interface__
    if isinstance(shp, dict):
        return shp["type"].lower(), shp["coordinates"]
    if shapetype is None:
        raise TypeError("give a shapely geometry, a GeoJSON mapping or a shapetype")
    return shapetype.lower(), shp


def _xy(coords):
    return [(float(c[0]), float(c[1])) for c in coords]


def _shapely():
    try:
        import shapely

        return shapely
    except ImportError:
        return None


class GridIntersect:
    """Points, lines and polygons against the cells of a flors grid, as
    ``flopy.utils.GridIntersect``.

    Results come sorted by cell id. ``ixshapes`` holds shapely geometries for points and
    lines when shapely is installed; polygon pieces are not built yet (areas are).
    """

    def __init__(self, mfgrid, method=None, rtree=True, local=False):
        if local:
            raise NotImplementedError("flors intersects in world coordinates only")
        self.mfgrid = mfgrid
        self.method = method or "vertex"
        self.rtree = rtree
        self.local = local
        build = {
            "structured": _flors.GridIntersect.structured,
            "vertex": _flors.GridIntersect.vertex,
            "unstructured": _flors.GridIntersect.unstructured,
        }[mfgrid.grid_type]
        self._gi = build(mfgrid._g)

    def _rec(self, cellids, extra, int_ids=True):
        # FloPy stores the legacy cellids column of vertex grids as int for points and as
        # objects for lines and polygons.
        n = len(cellids)
        structured = self.mfgrid.grid_type == "structured"
        names = ["cellids", "cellid"] + (["row", "col"] if structured else [])
        formats = ["O" if structured or not int_ids else int, int]
        formats += [int, int] if structured else []
        names += [e[0] for e in extra]
        formats += [e[1] for e in extra]
        rec = np.recarray(n, names=names, formats=formats)
        rec.cellid = cellids
        if structured:
            ncol = self.mfgrid.ncol
            # FloPy zips numpy int arrays, so the tuples hold numpy ints, not Python ints.
            row = np.asarray(cellids, dtype=int) // ncol
            col = np.asarray(cellids, dtype=int) % ncol
            rec.row, rec.col = row, col
            tuples = np.empty(n, dtype=object)
            tuples[:] = list(zip(row, col))
            rec.cellids = tuples
        else:
            rec.cellids = cellids
        return rec

    def intersect(
        self,
        shp,
        shapetype=None,
        sort_by_cellid=True,
        return_all_intersections=False,
        contains_centroid=False,
        min_area_fraction=None,
        handle_z=False,
        geo_dataframe=None,
    ):
        """Cells a shape meets, with the length (lines) or area (polygons) inside each."""
        if geo_dataframe:
            raise NotImplementedError("GeoDataFrame results are not built yet")
        if contains_centroid or handle_z:
            raise NotImplementedError("contains_centroid and handle_z are not built yet")
        kind, coords = _geo(shp, shapetype)
        sh = _shapely()
        if kind in ("point", "multipoint"):
            pts = _xy([coords] if kind == "point" else coords)
            hits = self._gi.points(pts, bool(return_all_intersections))
            rec = self._rec([h[0] for h in hits], [("ixshapes", "O")])
            if sh is not None:
                shapes = [sh.Point(p[0]) if len(p) == 1 else sh.MultiPoint(p) for _, p in hits]
                rec.ixshapes = np.array(shapes + [None], dtype=object)[:-1]
            return rec
        if kind in ("linestring", "linearring", "multilinestring"):
            parts = [_xy(coords)] if kind != "multilinestring" else [_xy(p) for p in coords]
            hits = self._gi.lines(parts, bool(return_all_intersections))
            extra = [("ixshapes", "O"), ("lengths", float)]
            rec = self._rec([h[0] for h in hits], extra, int_ids=False)
            rec.lengths = [h[1] for h in hits]
            if sh is not None:
                shapes = [
                    sh.LineString(p[0]) if len(p) == 1 else sh.MultiLineString(p)
                    for _, _, p in hits
                ]
                rec.ixshapes = np.array(shapes + [None], dtype=object)[:-1]
            return rec
        if kind in ("polygon", "multipolygon"):
            polys = [coords] if kind == "polygon" else coords
            parts = [(_xy(p[0]), [_xy(h) for h in p[1:]]) for p in polys]
            frac = None if min_area_fraction is None else float(min_area_fraction)
            hits = self._gi.polygons(parts, frac)
            extra = [("ixshapes", "O"), ("areas", float)]
            rec = self._rec([h[0] for h in hits], extra, int_ids=False)
            rec.areas = [h[1] for h in hits]
            return rec
        raise TypeError(f"Shapetype {kind} is not supported")

    def points_to_cellids(self, pts, handle_z=False, dataframe=True):
        """The lowest cell id holding each point, one row per point; with ``handle_z``
        also the layer from the point's z."""
        geoms = pts if isinstance(pts, (list, tuple, np.ndarray)) else [pts]
        coords = []
        for g in geoms:
            kind, c = _geo(g, "point")
            coords += [c] if kind == "point" else list(c)
        has_z = all(len(c) > 2 for c in coords)
        if handle_z and has_z:
            res = self._gi.points_to_cellids_z([tuple(float(v) for v in c[:3]) for c in coords])
            cells = [-1 if c is None else c for c, _ in res]
            layers = [-1 if c is None or k is None else k for c, k in res]
        else:
            cells = [-1 if c is None else c for c in self._gi.points_to_cellids(_xy(coords))]
            layers = None
        rec = self._rec(cells, [])
        out = np.recarray(len(cells), dtype=[("shp_id", int)] + rec.dtype.descr)
        out.shp_id = np.arange(len(cells))
        for name in rec.dtype.names:
            out[name] = rec[name]
        if self.mfgrid.grid_type == "structured":
            bad = np.asarray(cells) < 0
            out.row[bad], out.col[bad] = -1, -1
            for i in np.nonzero(bad)[0]:
                out.cellids[i] = -1
        if layers is not None:
            full = np.recarray(len(cells), dtype=out.dtype.descr + [("layer", int)])
            for name in out.dtype.names:
                full[name] = out[name]
            full.layer = layers
            out = full
        if dataframe:
            import pandas as pd

            df = pd.DataFrame(out).replace(-1, pd.NA)
            return df.set_index("shp_id")
        return np.ma.masked_where(out.cellid < 0, out)
