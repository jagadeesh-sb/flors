# flors from Python

The Python package `flors` puts FloPy 3.12.0's names on top of the Rust library: class
names, argument names, array shapes and dtypes. For the parts it wraps, a MODFLOW 6 script
written for FloPy switches by changing its import. The full list of what is wrapped and what
is not wrapped yet is in [../crates/flors-py/README.md](../crates/flors-py/README.md); the
deliberate differences are in [differences.md](differences.md).

## Install

There is no release on PyPI yet. Build the wheel from this repository. You need Rust
(stable), Python with numpy, and maturin:

```bash
python -m pip install maturin
cd crates/flors-py
python -m maturin build --release
python -m pip install --force-reinstall ../../target/wheels/flors-0.1.0-cp310-abi3-win_amd64.whl
```

The wheel uses Python's stable ABI (abi3), so one wheel per platform is tagged for CPython
3.10 and newer; its name ends in your platform. Only the Windows x64 abi3 wheel has been
built and tested so far, on CPython 3.12 (`pyproject.toml` allows Python 3.10 or newer).
The CI test job also builds a wheel on Linux and runs the Python tests on it; it has run
on GitHub since pull request #6, so far with the cp312 wheel built before abi3. shapely is
optional; with it, point and line intersections carry shapely geometries in `ixshapes`.

## FloPy and flors side by side

The script below is run twice, once as written and once with `import flopy` changed to
`import flors as flopy`. Nothing else changes. `examples` is the examples folder of the
MODFLOW 6 distribution and `mf6` the MODFLOW 6 program.

```python
import flopy
from shapely.geometry import LineString

sim = flopy.mf6.MFSimulation.load(sim_ws=f"{examples}/ex-gwf-twri01", exe_name=mf6)
gwf = sim.get_model()
k = gwf.npf.k.array
gwf.npf.k.set_data(k * 2.0)
sim.set_sim_path(out)
sim.write_simulation()
ok, _ = sim.run_simulation()

hds = flopy.utils.HeadFile(f"{out}/ex-gwf-twri01.hds")
h = hds.get_data(totim=hds.get_times()[-1])
cbc = flopy.utils.CellBudgetFile(f"{out}/ex-gwf-twri01.cbc")
fjf = cbc.get_data(text="FLOW-JA-FACE")
grid = gwf.modelgrid
gi = flopy.utils.GridIntersect(grid)
line = LineString([(1000.0, 1000.0), (60000.0, 40000.0)])
cells = gi.intersect(line).cellids
```

Run on 22 Dec 2026 with MODFLOW 6.8.2, FloPy 3.12.0, numpy 1.26.4 and shapely 2.0.2,
with the flors wheel built from this branch, the two runs gave:

| | FloPy | flors |
|---|---|---|
| `ok` | True | True |
| `h` | shape (5, 15, 15), float64 | shape (5, 15, 15), float64, equal to FloPy's in every bit |
| `fjf` | 1 record, shape (1, 1, 7125) | 1 record, shape (1, 1, 7125), equal in every bit |
| `cells` | 19 cells | the same 19 cells, in the same order |
| K of layer 1 after the change | 0.002 | 0.002 |

The comparison script ran the code block of this page as it is written; it is not kept in
the repository.

## What the module paths are

`flors.mf6`, `flors.mf6.utils`, `flors.utils`, `flors.utils.binaryfile`,
`flors.utils.mflistfile`, `flors.utils.gridintersect`, `flors.utils.observationfile`,
`flors.discretization` and its `structuredgrid`, `vertexgrid` and `unstructuredgrid`
modules hold the same names as their FloPy modules, for the parts that are wrapped. So
`import flors.utils.binaryfile as bf` works as `import flopy.utils.binaryfile as bf` does.

## What is wrapped

- Output readers: `HeadFile`, `UcnFile`, `CellBudgetFile`, `MfGrdFile`, `Mf6ListBudget`,
  `Mf6Obs` and `CsvFile`.
- Grids: `StructuredGrid`, `VertexGrid` and `UnstructuredGrid`, and `GridIntersect` for
  points, lines and polygons.
- `MFSimulation.load`, `get_model`, `get_package`, `model_names`, `set_sim_path`,
  `write_simulation` and `run_simulation`; a model's packages by type, name or file name,
  and `modelgrid`; every package variable as a data object with `.array`, `get_data`,
  `set_data` and `has_data`.

## Not wrapped yet

The main gaps, from [../crates/flors-py/README.md](../crates/flors-py/README.md), where
the full list is:

- Building a simulation from nothing: `MFSimulation()` raises `NotImplementedError`.
  Load an existing simulation, or build it in Rust ([inputs.md](inputs.md)).
- `load_only`, `run_simulation(report=True)` and parallel runs raise
  `NotImplementedError`.
- Some FloPy arguments are accepted and ignored, among them `strict`, `verbosity_level`,
  `write_headers` and `silent`.
- The `output` accessor on models (so `model.output.zonebudget`; build
  `flors.ZoneBudget6` and `flors.ZoneFile6` instead), `ZoneBudget6.load`,
  `ZoneFile6.load`, FloPy's `ZoneBudget` class, MODPATH, Gridgen and Triangle,
  postprocessing, plotting and export.

## Tests

```bash
set FLORS_MF6=<path to mf6>
python -m pytest crates/flors-py/tests
```

The tests run official examples with MODFLOW 6, read every output with FloPy 3.12.0 and
with flors, and require equal values, shapes and dtypes. Each test file also plants a
fault and requires the comparison to catch it. On 22 and 23 Dec 2026, 212 tests passed.
