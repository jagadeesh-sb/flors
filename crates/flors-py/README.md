# flors for Python

A Python package with FloPy's names on top of flors, the Rust rewrite of FloPy for
MODFLOW 6. Reading output, building grids, intersecting shapes, building a simulation
from nothing, and loading, editing, writing and running a simulation keep FloPy 3.12.0's
class names, argument names, array shapes and dtypes, so a MODFLOW 6 script can switch by
changing its import. The build classes and what they cover are in
[docs/python.md](../../docs/python.md#building-a-simulation-from-nothing). Some arguments
are accepted but have no effect yet; "Not wrapped yet" below lists them.

The native part (`flors._flors`, built with PyO3 and the `numpy` crate) only moves data
between flors and numpy. The FloPy-shaped behaviour lives in the pure-Python package
`python/flors`.

## Install

```bash
python -m pip install flors
```

CPython 3.10 or newer. The full tests run on Python 3.12; each wheel is smoke-tested on
3.10 and 3.15. Wheels are built for Linux x86_64,
macOS (arm64 and x86_64) and Windows x64; elsewhere pip builds from the source release,
which needs Rust (stable).

To build the wheel from the repository instead, you need Rust (stable), Python with
numpy, and maturin:

```bash
python -m pip install --user maturin
cd crates/flors-py
python -m maturin build --release
python -m pip install --user --force-reinstall ../../target/wheels/flors-0.1.0-cp310-abi3-win_amd64.whl
```

The wheel uses Python's stable ABI (abi3): one wheel per platform is tagged for CPython
3.10 and newer, and its name ends in your platform. CI builds and smoke-tests the Linux,
macOS and Windows wheels; the full test suite runs on Linux and Windows. shapely is optional: with it, point and line
intersections carry shapely geometries in `ixshapes`.

## FloPy and flors side by side

```python
# FloPy                                         # flors
import flopy                                    import flors as flopy

sim = flopy.mf6.MFSimulation.load(              sim = flopy.mf6.MFSimulation.load(
    sim_ws="model", exe_name="mf6")                 sim_ws="model", exe_name="mf6")
gwf = sim.get_model()                           gwf = sim.get_model()
k = gwf.npf.k.array                             k = gwf.npf.k.array
gwf.npf.k.set_data(k * 2.0)                     gwf.npf.k.set_data(k * 2.0)
sim.set_sim_path("model_k2")                    sim.set_sim_path("model_k2")
sim.write_simulation()                          sim.write_simulation()
ok, _ = sim.run_simulation()                    ok, _ = sim.run_simulation()

hds = flopy.utils.HeadFile("model_k2/m.hds")    hds = flopy.utils.HeadFile("model_k2/m.hds")
h = hds.get_data(totim=hds.get_times()[-1])     h = hds.get_data(totim=hds.get_times()[-1])
cbc = flopy.utils.CellBudgetFile("m.cbc")       cbc = flopy.utils.CellBudgetFile("m.cbc")
fjf = cbc.get_data(text="FLOW-JA-FACE")         fjf = cbc.get_data(text="FLOW-JA-FACE")
grid = gwf.modelgrid                            grid = gwf.modelgrid
gi = flopy.utils.GridIntersect(grid)            gi = flopy.utils.GridIntersect(grid)
cells = gi.intersect(line).cellids              cells = gi.intersect(line).cellids
```

The right-hand column is the left-hand column with one line changed. `flors.mf6`,
`flors.mf6.utils`, `flors.utils`, `flors.utils.binaryfile`, `flors.utils.mflistfile`,
`flors.utils.gridintersect`, `flors.utils.observationfile`, `flors.discretization` and
its `structuredgrid`, `vertexgrid` and `unstructuredgrid` modules hold the same names as
their FloPy modules, for the parts listed below.

## What is wrapped

- Output readers: `HeadFile`, `UcnFile`, `CellBudgetFile`, `MfGrdFile`, `Mf6ListBudget`,
  `Mf6Obs` and `CsvFile`, with `get_data`, `get_alldata`, `get_times`, `get_kstpkper`,
  `get_ts`, `get_record`, `get_indices`, `get_unique_record_names`,
  `get_unique_package_names`, `recordarray`, `list_records`, `get_nrecords` and the
  list-budget methods.
- Grids: `StructuredGrid`, `VertexGrid` and `UnstructuredGrid` with cell centres,
  vertices, elevations, thickness, area, extent, coordinates, `intersect` (with z for
  structured and vertex grids), `get_lrc`, `get_node` and `get_cell_vertices`.
- `GridIntersect` (shapely method, world coordinates): points, lines and polygons,
  `min_area_fraction`, and `points_to_cellids`.
- Zone budgets: `ZoneBudget6` and `ZoneFile6` (also `flors.utils.zonbud`) with
  `add_package`, `write_input`, `run_model`, `get_budget` (`names`, `zones`, `net`,
  `pivot`), `get_dataframes` and `get_volumetric_budget`; `ZoneFile6.layered = True` writes
  IZONE LAYERED, which FloPy does not write.
- `MFSimulation.load`, `get_model`, `get_package`, `model_names`, `set_sim_path`,
  `write_simulation`, `run_simulation`; `MFModel` packages by type, name or file name, and
  `modelgrid`; every package variable as a data object with `.array`, `get_data`,
  `set_data` and `has_data`.

## Tests

```bash
set FLORS_MF6=D:\path\to\mf6.exe
python -m pytest crates/flors-py/tests
```

The suite runs five official examples (ex-gwf-advtidal for DIS, ex-gwf-u1disv for DISV,
ex-gwf-rad-disu for DISU, ex-gwt-mt3dms-p01a for GWT, ex-gwe-danckwerts for GWE), reads
their output with FloPy 3.12.0 and with flors, and requires equal values, shapes and dtypes.
Values stored in files compare exactly. GridIntersect lengths and areas are computed
geometry and compare to a relative 1e-11. Each test file also plants a fault and requires
the comparison to catch it. `FLORS_EXAMPLES` points at another examples folder. The zone
budget tests run zbud6 from the folder of `FLORS_MF6`.

## Speed

`python bench_import.py` times a fresh-process import and 100 reads of one head file
(open, then `get_alldata`), and writes `results/python_times.json`. The run kept in that
file, on a Windows 11 machine shared with other MODFLOW jobs at the time:

| What | flors | FloPy 3.12.0 |
| --- | --- | --- |
| Import in a fresh process, median of 15 (numpy alone: 2.28 s) | 2.33 s | 21.42 s |
| 100 reads of `ex-gwf-advtidal.hds` (1.36 MB, 1083 records), median of 5 | 0.90 s | 19.25 s |

The machine was busy, so the times are long and noisy (FloPy's import ranged from
17.1 s to 22.6 s). Most of flors' import time is numpy's.

These are from 22 December 2026 on a busy machine and are kept as a record. The timings
on a quiet machine (23 December 2026: import median of 30, flors 0.209 s, FloPy 1.572 s,
numpy alone 0.199 s) are in [docs/performance.md](https://github.com/jagadeesh-sb/flors/blob/main/docs/performance.md).

## Not wrapped yet

Each item is not built yet. Unless marked otherwise, it belongs to a later pass of STATUS
step 6 (this Python package); items marked "out of scope" stay in FloPy for now, as
`pm/parity.md` records.

- Parts of building a simulation from nothing in Python (each raises
  NotImplementedError): the child packages TAS, ATS, TVK, TVS, NCF, GNC, HPC and the
  exchange movers MVR, MVT and MVE; child classes such as `ModflowUtlts` made on their own
  with a package as parent; `ModflowUtllaktab`, `ModflowUtlsfrtab`, `ModflowUtlspc` and
  `ModflowUtlspca`; arrays given as a dict (FACTOR, IPRN, external files);
  `loading_package=True`; `model_rel_path`; and simulation-level packages added to a
  loaded simulation. The build arguments `verbosity_level`, `write_headers`, `use_pandas`
  and `lazy_io` have no effect yet. `.empty()` templates, `get_package_list` and
  `MFSimulation.remove_package` are not built yet. After `remove_package`, FloPy writes
  the other packages of the model name file in reverse order; flors keeps their order.
- `load_only`, `run_simulation(report=True)` and parallel runs (`processors`) raise
  NotImplementedError.
- Arguments accepted and ignored: `MFSimulation.load`'s `strict`, `verbosity_level`,
  `verify_data`, `write_headers`, `lazy_io` and `use_pandas`; `write_simulation`'s
  `ext_file_action` and `silent`; `run_simulation`'s `silent`, `pause` and any other
  keyword argument (MODFLOW 6's output is captured, never printed). flors always starts
  each file with its own one-line header (`# gwf-npf written by flors 0.1.0`), also when
  `write_headers=False`, where FloPy writes none.
- Child packages named with FILEIN (time series, observations of a package, TAS): flors
  reads and writes them with their parent, but they are not separate package objects,
  while FloPy lists them in `packagelist`.
- List data differences: entries that name a time series stay numbers when they are
  numbers (FloPy turns the whole column into strings), a missing boundname is None (FloPy
  gives NaN), and keywords in records keep the file's case (FloPy lowers them).
- Record shapes FloPy gives that flors does not give yet: OBS `continuous` as a dict keyed
  by output file (flors gives one record array), NPF `cvoptions` as a list, the `_label`
  columns of print-format records such as `headprintrecord`, and float columns with NaN
  for the ragged SFR `connectiondata` ids (flors gives whole numbers and None).
- Array values without their FACTOR: flors applies FACTOR as it reads a file, so
  `get_data(apply_mult=False)` gives the same values as `.array` (FloPy gives the stored
  values), and `set_data(..., multiplier=m)` writes the values times `m` with no FACTOR.
- `CellBudgetFile(modelgrid=...)` and IMETH 6 time series of anything but `q`.
- `headers` and `get_position` on `HeadFile` and `CellBudgetFile` (flors keeps no byte
  positions of records), and the `flopy.utils.postprocessing` module.
- `Mf6ListBudget.get_dataframes`, `get_model_runtime`, `get_reduced_pumping`, and time
  units other than days.
- Single precision files (MODFLOW 6 writes double precision only).
- GridIntersect: GeoDataFrame results, `contains_centroid`, `handle_z`, `local=True`, and
  polygon pieces in `ixshapes` (the areas are there; the pieces are None).
- `VertexGrid` built from `cell1d`.
- The `output` accessor on models (so `model.output.zonebudget`), `ZoneBudget6.load`,
  `ZoneFile6.load` and `ZoneBudget6.export`, FloPy's `ZoneBudget` class, MODPATH, Gridgen
  and Triangle wrappers.
- Out of scope: plotting (`PlotMapView`, `PlotCrossSection`), export (NetCDF,
  shapefiles, VTK), CRS handling and rasters.
- MODFLOW 2005 and other pre-MODFLOW 6 models.
