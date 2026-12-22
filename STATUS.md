# flors status (22 Dec 2026)

flors = FloPy in Rust, for MODFLOW 6 only. Design: `pm/decisions/0001`.

## Done and tested

- All 130 MODFLOW 6.8.2 definition files embedded and parsed (`src/dfn.rs`).
- One writer for every component, checking names and kinds when set (`src/package.rs`).
- Simulation and model name files, run mf6 (`src/sim.rs`).
- Structured head file reader (`src/output.rs`).
- Lesson 2 model: well cell head -4.609678444852525, same as FloPy 3.12.0 and ModelMuse.
- Planted fault test: 20 percent more pumping moves the head.

Run: `set FLORS_MF6=<path to mf6.exe>` then `cargo test --release`. Without FLORS_MF6 the two
model-run tests skip.

## Not built yet, in order

1. Budget file and grid (.grb) readers.
2. Load existing MODFLOW 6 input files back into flors.
3. Run all MODFLOW 6 official example models through flors and FloPy; heads must match.
4. Generated typed structs per package, so wrong names fail at compile time.
5. Grid tools: which cells a line, point or polygon falls in.
6. Python package (PyO3) with a FloPy-like API.
7. Run MODFLOW 6 as a library (libmf6) for fast calibration loops.

## Open

- Not in git yet: business email for commits to be confirmed.
- House gates (`smart-bhujal-code`) are Python-only; Rust equivalents (clippy, rustfmt,
  coverage) not set up yet.
