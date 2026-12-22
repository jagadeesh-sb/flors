# Benchmarks: flors against FloPy

The scripts here time FloPy 3.12.0 and flors 0.1.0 on the 113 official MODFLOW
6.8.2 examples and in a calibration loop, and draw the charts in `docs/images/`.
The write-up is in [docs/performance.md](../docs/performance.md) and
[docs/validation.md](../docs/validation.md).

## Numbers of 22 and 23 December 2026

Three repeats, 23:35 on 22 December to 00:58 on 23 December (India time), on a
laptop with a 13th Gen Intel Core i7-13620H (16 logical CPUs), 23.6 GiB RAM and
Windows 11. Python 3.12.10, numpy 1.26.4, FloPy 3.12.0, MODFLOW 6.8.2, rustc
1.99.0 (release build), flors at commit 1b6f78e. No other mf6, cargo or rustc
process ran during the repeats (`results/runs/r*/meta.json`).

Seconds summed over the 113 examples, fastest of the three repeats, printed by
`python bench/scripts/summarize.py`:

| Step | FloPy | flors | Faster |
|---|---:|---:|---:|
| Load | 142.3 | 9.63 | 14.8x |
| Write | 123.6 | 7.53 | 16.4x |
| Read every output file | 127.3 | 23.52 | 5.4x |
| MODFLOW 6 runs (same program both sides) | 1916.3 | 1871.4 | 1.0x |
| Whole cycle: load, write, run, read | 2314.4 | 1912.7 | 1.2x |

Import in a fresh Python process, median of 30: FloPy 1.572 s, flors 0.209 s,
numpy alone 0.199 s.

Calibration loop on `ex-gwf-twri01`, 50 runs of change, write, run, read, whole
process timed, fastest repeat: FloPy 11.89 s, flors from Python 7.04 s, flors
from Rust 4.84 s, MODFLOW 6 alone 4.49 s. MODFLOW 6 took 57%, 79% and 77% of
the three tools' totals.

The golden test, run in each repeat, printed the same agreement counts every
time: flors equals the original run bit for bit in 113 of 113 examples (685 of
685 files), equals FloPy in 3531 of 3531 series, and 17,107,776 input numbers
are exact with 0 different.

## Rerun

From the repository root, with the flors Python package installed (see
`crates/flors-py/README.md`) and psutil, numba and matplotlib available:

```sh
set FLORS_MF6=D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64\bin\mf6.exe
python scripts/golden.py                     # once: references and the golden cache
cargo build --release --manifest-path bench/calib-rs/Cargo.toml --target-dir target
python bench/scripts/repeat.py --run r1
python bench/scripts/repeat.py --run r2 --flors-first
python bench/scripts/repeat.py --run r3
python bench/scripts/summarize.py
python bench/scripts/plot.py
```

Each repeat took about 26 minutes on the machine above: 14 minutes for FloPy,
11 minutes for flors (most of both is MODFLOW 6), and about a minute for the
imports and the calibration loop. `--flors-first` swaps the order of the two
long steps, so a machine that slows down over time does not favour one side.

`repeat.py` needs the golden references and the cache that `scripts/golden.py`
makes (12 GB for all examples, in `%LOCALAPPDATA%\flors\golden-cache` unless
`FLORS_GOLDEN_CACHE` is set), because its flors step is the golden test. It
reads the cache, adds to it only an original run that is missing, and does not
touch the references.

## What each script does

| Script | Purpose |
|---|---|
| `scripts/repeat.py` | One timed repeat: waits for a quiet machine, then runs the four steps below and writes `results/runs/<run>/` |
| `scripts/machine.py` | Counts mf6, cargo, rustc and python processes and CPU use; waits up to 20 minutes for a quiet machine |
| `scripts/cold_import.py` | numpy, flors and FloPy imported in fresh processes, in turn: `import.json` |
| `scripts/time_flopy.py` | FloPy loads, writes, runs and reads every example, one fresh process each: `flopy.json` |
| `cargo test --release --test golden` | flors does the same and checks the results (`FLORS_BENCH_OUT`): `flors.json`, `golden.log` |
| `scripts/calib_loop.py` | The calibration loop with FloPy, flors from Python, flors from Rust and MODFLOW 6 alone: `calib.json` |
| `calib-rs/` | The Rust side of the calibration loop, a small crate that uses flors by path |
| `scripts/summarize.py` | Min and median over the repeats: `results/summary.json` |
| `scripts/plot.py`, `scripts/plot_style.py` | The four charts and `docs/images/summary.json`; stops if two labels overlap |

## Results files

- `results/runs/r1`, `r2`, `r3`: the raw timings of each repeat, with the
  record of what else was running (`meta.json`) and the golden test's log.
- `results/summary.json`: what `summarize.py` made of them, per step and per
  example.
- `results/flopy_times.json`, `results/flors_times.json` and
  `results/flopy_failures.json`: from the golden run of 22 December 2026,
  written by `scripts/golden.py` and by the golden test with `FLORS_BENCH_OUT`.
  That run shared the machine with other MODFLOW 6 jobs, so its timings are
  slower and noisier than the repeats above, and they are no longer used for
  the charts. Its counts (FloPy loads, writes and runs 113 of 113 examples) are
  the ones the repeats printed again.

## Not measured

Other machines, Linux and macOS, models larger than the examples, and the flors
Python package on all 113 examples were not timed. Running MODFLOW 6 as a
library inside the same process (libmf6) is not built yet.
