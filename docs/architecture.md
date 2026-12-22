# Architecture and modules

flors builds, loads, writes and runs MODFLOW 6 simulations and reads their output, in
Rust, with a Python package on top that keeps FloPy 3.12.0's names. It covers part of what
FloPy does for MODFLOW 6; [../pm/parity.md](../pm/parity.md) lists what is built and what
is not built yet. This page explains how the code is divided and how one definition file
drives both writing and loading. Line counts were taken with `wc -l` on 22 Dec 2026.

## Design rules

- **The MODFLOW 6 definition files drive every package.** FloPy generates 104 package
  classes from the `.dfn` files that ship with MODFLOW 6. flors embeds the same 130 files
  (MODFLOW 6.8.2) and uses one generic `Package` for all of them
  ([decision 0001](../pm/decisions/0001-definition-files-drive-everything.md)). A new
  MODFLOW 6 release is picked up by replacing the `dfn` folder and rerunning the tests.
- **Checked when set, not when compiled.** A variable is checked against its definition
  (name, kind, record membership, block) when it is set; a package that lacks a required
  variable is refused before anything is written. Generated typed structs, which would move
  these checks to compile time, are not built yet.
- **Read input the way MODFLOW 6 reads it.** The loader follows MODFLOW 6's own readers
  (comments, words, blocks, array control records), so a loaded simulation writes back to
  input that MODFLOW 6 runs the same way.
- **Compute what FloPy computes, in FloPy's order.** Grid coordinates, areas, model time
  and the listing-budget parse repeat FloPy's arithmetic in the same order, so values match
  FloPy bit for bit ([../NOTICE](../NOTICE) lists these places).
- **No dependencies.** The `flors` library uses only the Rust standard library. The
  Python bindings add `pyo3` and the `numpy` crate.

## Layout

| Path | Files | Lines | What it holds | FloPy counterpart |
|---|---:|---:|---|---|
| `crates/flors/build.rs` | 1 | 27 | Embeds every `dfn/*.dfn` file in the library | `mf6/utils/generate_classes.py` |
| `crates/flors/dfn/` | 130 | | MODFLOW 6.8.2 definition files, unchanged | The files FloPy's classes are generated from |
| `crates/flors/src/dfn.rs` | 1 | 237 | Parses a definition file into a `Spec`: blocks and variables in file order | `mf6/data/mfstructure.py` |
| `crates/flors/src/value.rs` | 1 | 255 | `Value`, `Array`, `Tok`, and how each is written as MODFLOW 6 text | `mf6/data/mfdatautil.py` |
| `crates/flors/src/package/` | 8 | 1,304 | `Package`: set and get, checks, defaults, required variables, writing | `mf6/mfpackage.py`, `mf6/data/` |
| `crates/flors/src/load/` | 6 | 1,239 | `load_simulation`: words, blocks, arrays and rows read as MODFLOW 6 reads them | `MFSimulation.load` |
| `crates/flors/src/sim/` | 5 | 1,002 | `Simulation`, `Model`, solutions, exchanges, lookups, renames, `model.output` | `mf6/mfsimbase.py`, `mf6/mfmodel.py` |
| `crates/flors/src/output/` | 8 | 1,635 | Head, budget, binary grid, listing-budget and observation readers | `utils/binaryfile`, `mf6/utils/binarygrid_util.py`, `utils/mflistfile.py`, `utils/observationfile.py` |
| `crates/flors/src/grid/` | 10 | 1,816 | Structured, vertex and unstructured grids, GridIntersect | `discretization/`, `utils/gridintersect.py` |
| `crates/flors/src/model_grid.rs` | 1 | 226 | A model's grid from its DIS, DISV or DISU package | `MFModel.modelgrid` |
| `crates/flors/src/time.rs` | 1 | 201 | `ModelTime` from TDIS | `discretization/modeltime.py` |
| `crates/flors-py/src/` | 12 | 1,312 | PyO3 bindings: move data between flors and numpy | |
| `crates/flors-py/python/flors/` | 12 | 2,316 | FloPy's names, argument names, shapes and dtypes, in Python | `flopy.mf6`, `flopy.utils`, `flopy.discretization` |

The library has 7,939 lines of Rust in `crates/flors/src/`, comments included; its tests
have 6,588 lines in `crates/flors/tests/`.

## How a definition file drives writing

Each `.dfn` entry describes one variable. This is `k` in `gwf-npf.dfn`:

```text
block griddata
name k
type double precision
shape (nodes)
reader readarray
layered true
optional
```

1. `build.rs` puts every `.dfn` file into the binary as text, so the library needs no data
   folder at run time.
2. `dfn::parse` turns a file into a `Spec`: its blocks in file order, each with its
   `VarSpec`s in file order (kind, shape, reader, optional, tagged, record members,
   default value, valid words, other spellings). `dfn::spec("gwf-npf")` returns it.
3. `Package::new("gwf-npf", "m.npf")` ties a package to its `Spec`.
4. `set("k", Array::Const(1e-4))` looks `k` up in the `Spec`, checks that the value's kind
   fits (`readarray` takes an `Array`, `integer` an `Int`, a record its members), that `k`
   is not only a member of a record, and that its block is not a numbered one;
   `set_in(kper, ...)` is the setter for numbered blocks such as stress periods. A wrong
   name, kind or block is an `Error`, and NaN or infinity is refused.
5. `render` writes a one-line header, then walks the `Spec`'s blocks in definition order.
   Numbered blocks are sorted by number; other repeated blocks keep their order. Each
   variable is written in definition order: keywords as words, tagged values as
   `NAME value`, arrays with their CONSTANT, INTERNAL or OPEN/CLOSE control record, records
   and list rows one per line. MAXBOUND is counted from the rows when left out, and an
   array-form package (RCHA, EVTA) gets its READASARRAYS keyword.
6. `Simulation::write` checks every package for required variables first, then writes
   `mfsim.nam`, TDIS, the solutions, each model's name file and packages (child packages
   such as time series and observations with their parent), and the exchanges, and copies
   the data files that packages name.

## How the same file drives loading

1. `load_simulation(dir)` reads `mfsim.nam` as component `sim-nam`, then TDIS, the
   solutions, each model name file and the packages it lists, and the exchanges
   (`load/simulation.rs`).
2. `load/lex.rs` splits a file into lines, words and blocks by MODFLOW 6's rules: comment
   lines (starting with `#`, `!` or `//`), quoted words, `BEGIN` and `END` lines, and the block's number or
   words on its `BEGIN` line.
3. `load/block.rs` matches each line of a block against the `Spec`: a keyword, a tagged
   value, a record or keystring, an array, or list rows.
4. `load/typing.rs` turns the words of a record or row into typed tokens, member by member:
   cell ids become `Tok::Cell` (zero-based), numbers become numbers, the rest stays text.
5. `load/array.rs` reads arrays by the rules of MODFLOW 6's `ArrayReaders.f90`: CONSTANT,
   INTERNAL (kept with FACTOR applied) and OPEN/CLOSE (kept with its file, FACTOR, IPRN and
   BINARY).
6. Files named with FILEIN (time series, observations, ATS, MVR, lake and stream tables)
   are loaded as child packages of the package that names them. Files flors does not parse
   (heads from another run, for example) are kept by name and copied when the simulation
   is written.

The result is the same `Package` that `set` builds, so a loaded simulation can be changed
and written with the same calls.

## Output readers

The readers in `crates/flors/src/output/` do not use the definition files. They read the
bytes MODFLOW 6 wrote, the way FloPy 3.12.0 reads them: `HeadFile` (heads, concentration,
temperature, drawdown), `CellBudgetFile` with FloPy's record selection (`Selection`),
`GrbFile` for `.grb` files of every grid type, `ListBudget` for the budget tables in a
listing file, and `ObsFile` for observation output in CSV or binary. A model's own output
files are found from its name file, OC and OBS packages with `Model::output`, as FloPy's
`model.output` finds them ([outputs.md](outputs.md)).

## Python package

`crates/flors-py` builds one wheel named `flors`. The native module `flors._flors`
(PyO3 and the `numpy` crate) only moves data between flors and numpy arrays. The
FloPy-shaped behaviour (class names, keyword arguments, record arrays, error types) is in
pure Python under `python/flors`, which also registers FloPy's module paths
(`flors.mf6`, `flors.utils.binaryfile` and the others), so `import flors as flopy` works
for the parts that are wrapped ([python.md](python.md)).

## Tests

| File | What it checks |
|---|---|
| `tests/definitions.rs` | All 130 definition files parse, and every component renders |
| `tests/lesson2.rs` | A model built from nothing gives FloPy's well head; a planted change of pumping is caught |
| `tests/load.rs` | Parser cases and planted faults for the loader |
| `tests/readers.rs` | Every output reader against FloPy 3.12.0 fixtures, with planted faults |
| `tests/grids.rs` | Grids and GridIntersect against FloPy and shapely |
| `tests/api.rs` | Simulation, model and package calls against FloPy fixtures |
| `tests/examples.rs` | Every official example loads, writes back and runs with bit-identical output |
| `tests/golden.rs` | flors against FloPy's run and the original run on every example, outputs and input numbers |
| `tests/review_core.rs` | Faults found in review, each failing before its fix |
| `crates/flors-py/tests/` | The Python package against FloPy 3.12.0 on official examples |

[CONTRIBUTING.md](../CONTRIBUTING.md) says how to run them.
