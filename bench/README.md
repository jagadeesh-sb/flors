# Golden runs and timings: flors against FloPy

This folder holds the timing data from the golden runs: FloPy 3.12.0 and flors 0.1.0
each load, write, run (MODFLOW 6.8.2) and read all 113 official MODFLOW 6 examples.
The same runs check that flors gives the same results as FloPy and as the untouched
input; the checks are in `crates/flors/tests/golden.rs` and `scripts/golden.py`.

## What was found on 22 Dec 2026

Counts copied from the run output of that day:

- FloPy loads 113 of 113 examples, writes 113, runs 113 (`bench/results/flopy_failures.json`
  lists no failures).
- FloPy's run equals the original run in every output byte in 113 of 113 examples.
- flors equals the original run bit for bit in 113 of 113 examples (685 of 685 output files).
  Largest difference: 0.
- flors equals FloPy bit for bit in 113 of 113 examples (685 of 685 files, 3531 of 3531
  series). Largest difference: 0.
- Input parity: flors loaded FloPy's written input of all 113 examples and compared every
  number with the original's: 17,107,776 numbers exact, 0 equal only after FloPy's
  8-decimal rounding, 0 different. One item had no partner: `ex-gwe-geotherm` has OC
  period blocks 51 and 100 with NPER 50, and FloPy does not write period 100 (or the
  empty period 51). MODFLOW 6 never reaches those periods, so the outputs are the same.

Why no rounding shows: the example inputs were themselves written by FloPy (version
3.10.0.dev5 in their headers, 2704 of the 3305 files), so their numbers are already at
FloPy's 8 decimals and another FloPy round trip does not change them. Input with more
digits would show rounding; the planted test `input_parity_catches_a_changed_number`
checks that the count picks it up.

## Timings, 22 Dec 2026

Machine: Intel Core i7-13620H (16 logical CPUs), 23.6 GB RAM, Windows 11. Python 3.12.10,
numpy 1.26.4, FloPy 3.12.0, rustc 1.99.0 (release build). Four examples ran at a time on
both sides. The machine was shared with other jobs running MODFLOW 6 during both runs, so
single timings are noisy; the MODFLOW row below shows how noisy, since MODFLOW runs the
same input on both sides and should take the same time.

Seconds, summed over the 113 examples, with the median of the per-example ratio
(FloPy time divided by flors time) and its range:

| step | FloPy total | flors total | median ratio | min | max |
|---|---:|---:|---:|---:|---:|
| load | 292.0 | 23.38 | 54.0 | 2.0 | 2151.7 |
| write | 293.4 | 17.02 | 6.1 | 0.6 | 1063.3 |
| load + write | 585.5 | 40.40 | 14.2 | 1.7 | 1216.2 |
| read outputs | 330.2 | 51.91 | 25.9 | 1.4 | 1164.5 |
| MODFLOW 6 run | 4653.9 | 4979.5 | 0.8 | 0.2 | 4.2 |

On top of these, every FloPy job pays `import flopy` in a fresh process. Timed inside the
113 jobs (`import_s` in `bench/results/flopy_times.json`), that import took a median of
4.19 s, from 2.06 s to 20.67 s. A separate test after the jobs, 5 cold starts in a row
(`cold_import_s`), gave a median of 7.37 s. flors has no import step.

What each step covers:

- load: FloPy `MFSimulation.load`; flors `load_simulation`, per simulation folder.
- write: FloPy `write_simulation` with `write_headers=False`; flors `Simulation::write`.
- read outputs: open every output file, decode every record and hash its values. FloPy uses
  its readers (HeadFile, CellBudgetFile, MfGrdFile, Mf6Obs) with a numba hash; flors uses
  its own readers with the same hash in Rust.
- MODFLOW 6 run: wall time of `mf6.exe` on the written copy.

These are the only speed numbers measured for the golden runs. The Python import and
head-file read timings are in `crates/flors-py/README.md`
(`crates/flors-py/results/python_times.json`). Larger or different models, other machines
or an idle machine were not measured.

## Rerun

```sh
set FLORS_MF6=D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64\bin\mf6.exe
python scripts/golden.py
set FLORS_BENCH_OUT=bench/results/flors_times.json
cargo test --release --test golden -- --nocapture
python bench/scripts/summarize.py
```

- `scripts/golden.py` writes the references (`crates/flors/tests/golden/*.json`, 1.0 MB),
  `bench/results/flopy_times.json` and `bench/results/flopy_failures.json`. `--only NAME`
  reruns some examples; `--jobs` sets how many run at a time (default 4).
- The runs are cached in `FLORS_GOLDEN_CACHE` (default `%LOCALAPPDATA%\flors\golden-cache`,
  12 GB for all examples), keyed by example and a hash of its input files. The original
  runs once per input; FloPy's run is replaced on each `golden.py` run.
- `FLORS_GOLDEN_ONLY=NAME` narrows the Rust test to examples whose name contains NAME.
- `bench/scripts/summarize.py` writes `bench/results/summary.json`, with every example's
  times on both sides, for charts.
- One full pass of `golden.py` took 2378 s on 22 Dec, with the originals already cached
  (`wall_s` in `bench/results/flopy_times.json`). The Rust test's wall time was not saved.
