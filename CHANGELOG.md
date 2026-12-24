# Changelog

## 0.1.0 (25 December 2026)

First version. Licence: Apache-2.0.

- The 130 MODFLOW 6.8.2 definition files embedded and parsed; one generic package for
  every component they define, with names, kinds, record members and blocks checked when
  a value is set, required variables checked before writing, and FloPy's defaults on
  request.
- Simulations, models, solutions, solution groups and exchanges: built, found, renamed,
  removed, moved with `set_sim_path`, written and run with MODFLOW 6.
- `load_simulation`: existing MODFLOW 6 input read by MODFLOW 6's own reading rules,
  CONSTANT, INTERNAL and OPEN/CLOSE arrays and lists, and the files packages name with
  FILEIN.
- Output readers for heads (and concentration and temperature), cell budgets, binary grid
  files, listing-file budgets and observation and budget CSV files, with FloPy's record
  selection.
- Structured, vertex and unstructured grids, a model's grid from its DIS, DISV or DISU
  package, GridIntersect for points, lines and polygons, and model time from TDIS.
- A Python package, `flors`, with FloPy 3.12.0's names for the readers, grids,
  GridIntersect and loading, editing, writing and running a simulation.
- Building a simulation from nothing in Python: `MFSimulation(...)` and the 103 package
  and model classes of `flopy.mf6` with FloPy's arguments, generated from the definition
  files, tested against FloPy's own build scripts (`docs/python.md`).
- Golden runs against FloPy 3.12.0 on all 113 official MODFLOW 6.8.2 examples (22 and
  23 Dec 2026): flors loads, writes and runs every example with output bit-identical to
  the original run (685 of 685 output files) and to FloPy's run (3531 of 3531 series), and
  17,107,776 input numbers equal the original's exactly, 0 differ. Timings in
  `bench/README.md`.
- An independent review found 36 issues; 35 are fixed (33 with a test that failed first, 2 in doc comments), and 1 is fixed only in part (Python column names for MAW, SFR and LAK; the rest is listed as not built).
- Zone budgets: FloPy's `ZoneBudget6` and `ZoneFile6` in Rust and Python (zone and name
  files, zbud6 runs, `get_budget`, and in Python `get_dataframes` and
  `get_volumetric_budget`), `model.output.zonebudget` in Rust, and a zone budget computed
  in Rust without zbud6.
- Documentation (`docs/`), three Rust examples (`examples/`), NOTICE, CITATION.cff,
  CONTRIBUTING.md and a CI workflow for Linux and Windows, which has run on GitHub since
  pull request #6.
- Packaging for crates.io and PyPI (`docs/release.md`): crate metadata, abi3 wheels for
  CPython 3.10 and newer, wheel and sdist jobs in CI with a smoke test, and a release
  workflow for tags. Nothing is published yet, and the new CI jobs have not run yet.

Not built yet: generated typed structs per package, MODFLOW 6 run as a library (libmf6),
the parts of building a simulation in Python listed in `docs/python.md`, and the FloPy
features listed as not built in `pm/parity.md`.
