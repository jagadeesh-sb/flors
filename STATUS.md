# flors status (24 Dec 2026, main)

flors = FloPy in Rust, for MODFLOW 6 only. Design: `pm/decisions/0001`. Feature by feature
against FloPy 3.12.0: `pm/parity.md`. Documentation: `docs/README.md`. Paths below are
under `crates/flors` unless named. Licence: Apache-2.0.

## Done and tested

- All 130 MODFLOW 6.8.2 definition files embedded and parsed (`src/dfn.rs`);
  `tests/definitions.rs`. They equal the release's `dfns` folder apart from line endings
  (`NOTICE`).
- One writer for every component, checking names, kinds and blocks when set, refusing NaN
  and infinity, and refusing a package that lacks a required variable; FloPy's defaults on
  request with `fill_defaults` (`src/package/`); `tests/definitions.rs`, `tests/api.rs`.
- Simulation and model name files, solutions and solution groups, exchanges, finding,
  renaming and removing packages and models, `set_sim_path`, running mf6 (`src/sim/`);
  `tests/api.rs`, `tests/lesson2.rs`.
- Lesson 2 model: well cell head -4.609678444852525, same as FloPy 3.12.0 and ModelMuse.
  Planted fault test: 20 percent more pumping moves the head (`tests/lesson2.rs`).
- Step 1, output readers: head (and concentration, temperature), cell budget, binary grid
  (.grb), listing-file budget, observation (CSV and binary) and budget CSV files
  (`src/output/`); `tests/readers.rs`.
- Step 2, loading existing MODFLOW 6 input (`src/load/`, `load_simulation`); `tests/load.rs`,
  `tests/examples.rs`.
- Step 3, all 113 official examples (runs of 22 and 23 Dec 2026): flors loads, writes and
  runs each one with output bit-identical to the original run (685 of 685 output files)
  and to FloPy's run (3531 of 3531 series); input parity 17,107,776 numbers exact, 0
  differ; FloPy loads, writes and runs 113 of 113. Counts and timings in
  `bench/README.md`; `tests/examples.rs`, `tests/golden.rs`.
- Step 5, grid tools: structured, vertex and unstructured grids, a model's grid from its
  DIS, DISV or DISU package, and GridIntersect for points, lines and polygons (`src/grid/`,
  `src/model_grid.rs`); `tests/grids.rs`, `tests/api.rs`.
- Model time from TDIS (`src/time.rs`) and a model's output files and readers, as FloPy's
  `model.output` (`src/sim/output.rs`); `tests/api.rs`.
- Step 6, first pass of the Python package with FloPy's names (`crates/flors-py`); 212
  Python tests passed. `crates/flors-py/README.md` lists what is wrapped and what is not
  wrapped yet.
- Step 6, building a simulation from nothing in Python with FloPy's classes and
  arguments (`crates/flors-py/python/flors/_build_*.py`, `crates/flors-py/src/build*.rs`);
  `crates/flors-py/tests/test_build_*.py`; 257 Python tests passed on 24 Dec 2026 under
  numpy 1.26.4 and numpy 2.5.5. What is built and not built yet:
  `docs/python.md`.
- Review: an independent review found 36 issues; 35 are fixed (33 with a test that failed first, 2 in doc comments), and 1 is fixed only in part (Python column names for MAW, SFR and LAK; the rest is listed as not built) (`tests/review_core.rs` and the `fix(...)` commits of wave C).
- Zone budgets, 24 Dec 2026: FloPy's `ZoneBudget6` and `ZoneFile6` (`src/zonebudget/`,
  `model_output(..).zonebudget(..)`, Python `flors.ZoneBudget6`): the zone and name files
  equal FloPy's, zbud6's output is byte for byte the same, and `get_budget` equals FloPy's
  on the DIS, DISV and DISU examples; a zone budget computed in Rust without zbud6 equals
  zbud6's CSV to every printed digit (`tests/zonebudget.rs`, `test_zonbud*.py`). After an
  independent review (zbud6 made executable in CI on Linux, the program found from the
  caller's folder and zbud6's lines printed through Python as in FloPy, one test made
  independent of order), on 24 Dec 2026 the Rust tests gave 103 passed, 0 failed, 4
  filtered out, and the Python tests 306 passed under numpy 1.26.4 and under numpy 2.5.5.
- Project files, 22 Dec 2026: `docs/` (inputs, outputs, Python, architecture,
  differences), three Rust examples in `examples/` (each run with MODFLOW 6.8.2),
  `NOTICE`, `CITATION.cff`, `CHANGELOG.md`, `CONTRIBUTING.md`, and a CI workflow
  `.github/workflows/ci.yml`.
- Release packaging, 24 Dec 2026 (`docs/release.md`): crates.io metadata and an include
  list (`cargo publish -p flors --dry-run` passes: 181 files, 204.6 KiB compressed), PyPI
  metadata and abi3 wheels (`cp310-abi3`, Python 3.10 or newer); the Windows wheel and the
  sdist built, and the 212 Python tests passed on that wheel under numpy 1.26.4 and 2.5.5.
  `scripts/smoke_wheel.py` and `scripts/release_check.py` each catch their planted faults.

## Run the tests

```sh
set FLORS_MF6=<path to mf6.exe>
cargo test --release -p flors -- --skip every_example --test-threads=2
```

Run on 22 Dec 2026 with FLORS_MF6 set: 91 passed, 0 failed, 4 filtered out, 49 s.
`--skip every_example` leaves out the tests that go through all 113 examples:
`every_example_gives_identical_output` (`tests/examples.rs`) and
`every_example_against_flopy_and_the_original` (`tests/golden.rs`) run MODFLOW 6 on every
example and are slow; `every_example_model_matches_flopy` and
`model_outputs_match_flopy_on_every_example` (`tests/api.rs`) load every example without
running MODFLOW 6. To run one slow test on a few examples, set `FLORS_EXAMPLES_ONLY=NAME`
(examples test) or `FLORS_GOLDEN_ONLY=NAME` (golden test); each keeps the examples whose
name contains NAME. `CONTRIBUTING.md` has every variable and the golden steps.

Tests that run MODFLOW 6 or read the official examples find them through
`tests/fixtures/need.rs` and fail when either is missing, unless `FLORS_ALLOW_SKIP=1` asks
for the skip, which is then printed. The examples are found in FLORS_EXAMPLES, else beside
the FLORS_MF6 distribution, else this machine's MODFLOW 6.8.2 folder. The Python tests
are run with `python -m pytest crates/flors-py/tests` after building the wheel
(`docs/python.md`).

## Not built yet, in order

4. Generated typed structs per package, so wrong names fail at compile time.
7. Run MODFLOW 6 as a library (libmf6) for fast calibration loops.

The FloPy features not built yet beyond these two steps (postprocessing, FloPy's
Python `ZoneBudget` class, Gridgen and Triangle wrappers, PRT track readers, the parts of
building a simulation from nothing in Python listed in `docs/python.md`, and others) are
listed in `pm/parity.md`.

## Open

- CI (pull request #6, 24 Dec 2026) passes on ubuntu-latest and windows-latest with
  MODFLOW 6.8.2, FloPy 3.12.0 and the numpy 2 that FloPy pulls in: format, clippy, the fast
  Rust tests, the golden subset (three examples), the Rust examples and 212 Python tests.
  The first runs found that, under numpy 2, flors gave integer arrays as int64 where FloPy
  gives int32 (fixed), and that rotated grid coordinates differ from the Windows-made
  fixtures by about one unit in the last place off Windows (that test now allows 4).
  The full golden run on all 113 examples and the timings were made on Windows only.
- `tests/review_core.rs` `loaded_and_written_wel_keeps_period_one_in_mf6` still returns
  early and passes when FLORS_MF6 or the examples are missing; it does not use
  `tests/fixtures/need.rs` like the other tests.
- Without FLORS_GOLDEN_CACHE and LOCALAPPDATA (Linux), `scripts/golden_cache.py` uses
  `~/.cache` and `tests/golden/harness/cache.rs` the temporary folder, so the two do not
  share runs. CI sets FLORS_GOLDEN_CACHE.
- `ruff check` reports 3 findings in `scripts/fixtures_grids.py` and
  `scripts/fixtures_readers.py`, and `ruff format --check` 4 files in `scripts/`;
  `crates/flors-py` is clean. CI runs no ruff step for that reason.
- `crates/flors/Cargo.toml` names `README.md` at the repository root as the crate readme;
  the root README was added in wave D.
- Licence: Apache-2.0, chosen by the owner on 23 Dec 2026, as for aquacrop-rs.
- Not published yet. The `wheels` and `sdist` jobs of `ci.yml` (Linux, macOS arm64 and
  x86_64, Windows) and `release.yml` have not run yet; the owner's steps before the first
  tag are in `docs/release.md`. `Cargo.lock` holds serde 1.0.229, which crates.io marks as
  yanked (a test-only dependency).
