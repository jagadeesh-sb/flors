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

## Building a simulation from nothing

`flors.mf6` holds a class for each of the 103 package and model classes that FloPy 3.12.0's
`flopy.mf6` offers to a build script (the five name-file classes, which FloPy makes
itself, are left out). Each is generated from the 130 MODFLOW 6.8.2 definition files when
flors is imported, with FloPy's name, its module path (`flors.mf6.modflow.mfgwfchd`) and
its constructor arguments in FloPy's order and with FloPy's defaults. So a FloPy build
script runs with `import flors as flopy`:

```python
import flors as flopy

sim = flopy.mf6.MFSimulation(sim_name="ex", sim_ws=ws, exe_name=mf6)
flopy.mf6.ModflowTdis(sim, nper=1, perioddata=[(1.0, 1, 1.0)])
flopy.mf6.ModflowIms(sim, complexity="simple")
gwf = flopy.mf6.ModflowGwf(sim, modelname="ex", save_flows=True)
flopy.mf6.ModflowGwfdis(gwf, nlay=3, nrow=10, ncol=10, botm=[-10.0, -20.0, -30.0])
flopy.mf6.ModflowGwfnpf(gwf, icelltype=[1, 0, 0], k=np.full((3, 10, 10), 5.0))
flopy.mf6.ModflowGwfic(gwf, strt=0.0)
flopy.mf6.ModflowGwfchd(gwf, stress_period_data={0: [((0, 0, 0), 1.0), ((0, 9, 9), 0.0)]})
flopy.mf6.ModflowGwfoc(gwf, head_filerecord="ex.hds", saverecord=[("HEAD", "ALL")])
sim.write_simulation()
ok, _ = sim.run_simulation()
```

What is built:

- `MFSimulation(sim_name, version, exe_name, sim_ws, ...)` with the simulation name-file
  options (`continue_`, `nocheck`, `memory_print_option`, `profile_option`, `maxerrors`,
  `print_input`); `write_simulation` and `run_simulation` as for a loaded simulation.
- GWF, GWT and GWE models (`ModflowGwf` and so on) with their name-file options, and
  every model package of the definition files. `ModflowPrt` and `ModflowEms` are made
  the same way but no test covers them yet.
- TDIS and IMS, and FloPy's rules for solutions: a new solution solves the models no
  solution solves yet, a new model joins the first solution, and
  `register_ims_package(ims, ["model"])` moves models from one solution to another.
- Exchanges (`ModflowGwfgwf`, `ModflowGwfgwt`, `ModflowGwfgwe` and the rest) with
  `exgtype`, `exgmnamea` and `exgmnameb`, and observations on an exchange.
- Arrays as a scalar (written CONSTANT), a list with one value per layer (LAYERED
  CONSTANT), a list mixing values and arrays per layer, or a numpy array; `stress_period_data`
  as a dict of lists or record arrays by period, or as one list for period 0, with a cell
  id as a tuple or spread over the row; options as booleans, strings and records.
- `observations=` and `timeseries=` on a package, `pkg.obs.initialize`,
  `pkg.ts.initialize` and `pkg.ts.append_package`, and a model's own `ModflowUtlobs`.
- FloPy's package names (`chd_0`, `chd_1`, given names in lower case) and file names
  (`model.chd`, `model_0.chd`); a package or solution given a name already there
  replaces the one holding it, as in FloPy; and a model's `remove_package` by package,
  name, type or file name.

The tests (`crates/flors-py/tests/test_build_*.py`) build each script twice, once with
FloPy 3.12.0 and once with flors: FloPy's `mf6_tutorial01.py`, its data tutorials 01 to
03 (`mf6_data_tutorial01.py` to `03.py`), a flow and transport model with two solutions,
a DISV model, a heat transport model, a model with every argument form above, two flow
models joined by an exchange, and a package whose time series are replaced with
`ts.initialize` before its observations are changed through `pkg.obs`. FloPy writes with
headers off and 17 significant digits. Both folders are then read with FloPy's loader and
every value of every package is compared, number by number. MODFLOW 6 is run on both,
except for data tutorials 02 and 03 (their model names are longer than the 16 characters
MODFLOW 6.8.2 allows, for FloPy's files too; with shorter names, data tutorial 03 still
stops in MODFLOW 6 because its time series `wl` starts at time 1.0), and every output
file other than the listing files must be equal byte for byte; heads and budgets are also
read and compared. Each case is run again with one value changed by one part in 2**40,
and both comparisons must catch it.

flors still writes its one-line header in every file, and it writes numbers in the
shortest form that reads back to the same double, so the files are not byte-equal to
FloPy's; the values are.

Not built yet, and raising `NotImplementedError` when given:

- the child packages TAS (`timearrayseries`), ATS (`ats_perioddata`), TVK and TVS
  (`perioddata` on NPF and STO), NCF (`packagedata` on DIS and DISV), GNC (`gncdata`),
  the exchange movers MVR, MVT and MVE (`perioddata` on an exchange) and HPC (`hpc_data`);
- `ModflowUtlts`, `ModflowUtltas` and the other child classes made on their own with a
  package as parent, and `ModflowUtllaktab`, `ModflowUtlsfrtab`, `ModflowUtlspc` and
  `ModflowUtlspca`;
- arrays given as a dict (`{"data": ..., "factor": ..., "filename": ...}`), so no FACTOR,
  IPRN or external files from a build script;
- `loading_package=True`, `model_rel_path` other than `"."`, and simulation-level
  packages added to a loaded simulation.

Accepted with no effect yet: `verbosity_level`, `write_headers`, `use_pandas` and
`lazy_io`. Also not built yet: `MFSimulation.remove_package` (for a built or a loaded
simulation), `.empty()` templates, `get_package_list`, cell ids spread over the row in
exchange data (give them as tuples), and FloPy's habit of writing the
packages of a model name file in reverse order after `remove_package` (flors keeps their
order; the tests compare those rows as a set).

Two FloPy 3.12.0 results that flors does not copy, because FloPy loses a package the
script made: a second solution made without `pname` takes the place of the first (from
two unnamed IMS packages in simulation `p`, FloPy writes only `p_0.ims` and lists it
for every model; flors writes `p.ims` and `p_0.ims`), and a second exchange of the same
type made without `filename` is dropped (FloPy's mfsim.nam lists only the first pair of
models; flors writes `p.gwfgwf` and `p_0.gwfgwf`).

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

- Parts of building a simulation from nothing, listed in the section above.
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
fault and requires the comparison to catch it. On 22 and 23 Dec 2026, 212 tests passed;
on 24 Dec 2026, with the build tests, 257 passed under numpy 1.26.4 and under numpy 2.5.5.
