# flors status (22 Dec 2026, branch integrate/wave-b)

flors = FloPy in Rust, for MODFLOW 6 only. Design: `pm/decisions/0001`. Feature by feature
against FloPy 3.12.0: `pm/parity.md`. Paths below are under `crates/flors` unless named.

## Done and tested

- All 130 MODFLOW 6.8.2 definition files embedded and parsed (`src/dfn.rs`);
  `tests/definitions.rs`.
- One writer for every component, checking names and kinds when set and refusing a package
  that lacks a required variable; FloPy's defaults on request with `fill_defaults`
  (`src/package/`); `tests/definitions.rs`, `tests/api.rs`.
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
- Step 3, all 113 official examples: flors loads, writes and runs each one, and its outputs
  equal the original run and FloPy's run bit for bit (counts and timings in
  `bench/README.md`); `tests/examples.rs`, `tests/golden.rs`.
- Step 5, grid tools: structured, vertex and unstructured grids, a model's grid from its
  DIS, DISV or DISU package, and GridIntersect for points, lines and polygons (`src/grid/`,
  `src/model_grid.rs`); `tests/grids.rs`, `tests/api.rs`.
- Model time from TDIS (`src/time.rs`) and a model's output files and readers, as FloPy's
  `model.output` (`src/sim/output.rs`); `tests/api.rs`.
- Step 6, first pass of the Python package with FloPy's names (`crates/flors-py`); its
  tests are in `crates/flors-py/tests`, and `crates/flors-py/README.md` lists what is wrapped
  and what is not wrapped yet.

## Run the tests

```sh
set FLORS_MF6=<path to mf6.exe>
cargo test --release -p flors -- --skip every_example
```

`--skip every_example` leaves out the tests that go through all 113 examples:
`every_example_gives_identical_output` (`tests/examples.rs`) and
`every_example_against_flopy_and_the_original` (`tests/golden.rs`) run MODFLOW 6 on every
example and are slow; `every_example_model_matches_flopy` and
`model_outputs_match_flopy_on_every_example` (`tests/api.rs`) load every example without
running MODFLOW 6. To run one slow test on a few examples, set `FLORS_EXAMPLES_ONLY=NAME`
(examples test) or `FLORS_GOLDEN_ONLY=NAME` (golden test); each keeps the examples whose
name contains NAME. Run with `--skip every_example` on 22 Dec, FLORS_MF6 set: 70 passed,
4 filtered out.

These tests need FLORS_MF6. Without it they return early and pass without checking
anything:

- `tests/lesson2.rs`: `lesson2_matches_flopy`, `changed_pumping_is_detected`.
- `tests/readers.rs`: `dis_outputs_match_flopy`, `disv_outputs_match_flopy`,
  `disu_outputs_match_flopy`, `gwt_outputs_match_flopy`, `gwe_outputs_match_flopy`,
  `planted_value_changes_fail_the_comparison`.
- `tests/api.rs`: `added_exchange_and_solution_group_run_like_the_original`,
  `set_sim_path_carries_data_files`, `model_output_files_open_after_a_run`.
- `tests/examples.rs`: `changed_input_is_detected`, `every_example_gives_identical_output`.
- `tests/golden.rs`: `every_example_against_flopy_and_the_original`,
  `a_changed_reference_hash_fails`.

Tests that read the official examples look in FLORS_EXAMPLES, or in the MODFLOW 6.8.2
`examples` folder on this machine, and return early when neither exists. The Python tests
are run with `python -m pytest crates/flors-py/tests` after building the wheel (see
`crates/flors-py/README.md`).

## Not built yet, in order

4. Generated typed structs per package, so wrong names fail at compile time.
7. Run MODFLOW 6 as a library (libmf6) for fast calibration loops.

The FloPy features not built yet beyond these two steps (postprocessing, zone budgets,
Gridgen and Triangle wrappers, PRT track readers, building a simulation from nothing in
Python, and others) are listed in `pm/parity.md`.

## Open

- House gates (`smart-bhujal-code`) are Python-only. `cargo fmt` and `cargo clippy` are run
  by hand before each commit; no Rust gate (CI job, hook or coverage floor) is set up yet.
