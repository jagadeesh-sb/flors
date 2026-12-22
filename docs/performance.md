# Performance

Measured on 22 and 23 December 2026, between 23:35 and 00:58 India time, in
three repeats on one machine. Each repeat timed the same steps on both sides;
the tables give the fastest of the three (min) and the middle one (median).

| | |
|---|---|
| Machine | Laptop, 13th Gen Intel Core i7-13620H, 16 logical CPUs, 23.6 GiB RAM, Windows 11 (10.0.26300) |
| Python side | FloPy 3.12.0, Python 3.12.10, numpy 1.26.4 |
| flors | 0.1.0 at commit 1b6f78e, rustc 1.99.0, release profile; the Python package built from the same commit with maturin |
| MODFLOW 6 | 6.8.2, the Windows release, the same `mf6.exe` on both sides |

MODFLOW 6 does the groundwater sums on both sides, and it is the same program
running the same input (its outputs are identical bit for bit, see
[validation.md](validation.md)). flors does not make MODFLOW 6 faster. What
flors replaces is the work around it: importing, loading, writing and reading.

## What else was running

Before each repeat and before each step, `bench/scripts/machine.py` counted the
mf6, cargo, rustc and python processes and measured CPU use over 3 seconds; a
repeat would have waited up to 20 minutes for no mf6, cargo or rustc process
and under 25% CPU. It never had to wait: every repeat started after the
3-second check, with 0 mf6, 0 cargo and 0 rustc processes, 2 python processes
(two idle desktop-automation servers) and 1.7% to 3.2% CPU. Before the flors
step of repeat 2 a third python process was counted and CPU was 8.9%: draft
charts were being drawn on the machine at that moment, for a few seconds. The
records are in `bench/results/runs/r*/meta.json`.

## Every example, step by step

Each of the 113 official MODFLOW 6.8.2 examples, through FloPy and through
flors, four examples at a time on both sides. Seconds summed over the 113
examples. FloPy runs from Python, one fresh process per example
(`bench/scripts/time_flopy.py`); flors runs from Rust (`cargo test --release
--test golden`).

| Step | FloPy, min | flors, min | Faster, min | FloPy, median | flors, median | Faster, median |
|---|---:|---:|---:|---:|---:|---:|
| Load | 142.3 s | 9.63 s | 14.8x | 145.7 s | 9.75 s | 14.9x |
| Write | 123.6 s | 7.53 s | 16.4x | 131.7 s | 7.79 s | 16.9x |
| Load + write | 270.9 s | 17.16 s | 15.8x | 274.0 s | 17.55 s | 15.6x |
| Read every output file | 127.3 s | 23.52 s | 5.4x | 128.2 s | 23.73 s | 5.4x |
| MODFLOW 6 runs | 1916.3 s | 1871.4 s | 1.02x | 1940.5 s | 1880.4 s | 1.03x |
| Whole cycle: load, write, run, read | 2314.4 s | 1912.7 s | 1.21x | 2342.7 s | 1922.9 s | 1.22x |

![Times faster](images/1_times_faster.png)

- **Load** is FloPy's `MFSimulation.load` and flors' `load_simulation`, for
  every simulation folder of the example (198 in all).
- **Write** is FloPy's `write_simulation` with `write_headers=False` and
  flors' `Simulation::write`.
- **Read** opens every output file (685 files), decodes every record and hashes
  its values. FloPy uses its readers (`HeadFile`, `CellBudgetFile`,
  `MfGrdFile`, `Mf6Obs`) with a numba-compiled hash; flors uses its own readers
  with the same hash in Rust. The hash is part of both times.
- **MODFLOW 6 runs** is the wall time of `mf6.exe` on the written input. The 2
  to 3 percent difference is not a flors gain: it is the same program on the
  same input, and the difference is how much the timings move between runs
  that share the machine four at a time.
- **Whole cycle** is the four steps added up. MODFLOW 6 takes 83% of FloPy's
  cycle and 98% of flors' cycle (min), so on these examples the whole cycle is
  1.2 times faster.

## Each example

![Load and write per example](images/3_per_example.png)

Per example, FloPy's fastest load + write time divided by flors' fastest is 16.7x
at the median, from 7.1x (`ex-gwe-danckwerts`, 0.30 s against 0.043 s) to 719x
(`ex-gwt-stallman`, 22.3 s against 0.031 s). The largest example,
`ex-gwf-sagehen`, takes FloPy 151 s and flors 9.0 s.

Per-example medians for the other steps: load 74x (3.6x to 811x), write 5.9x
(1.5x to 749x), read 38x (1.9x to 310x), MODFLOW 6 1.1x (0.8x to 2.6x), whole
cycle 1.9x (0.8x to 6.4x). The medians differ from the ratios of the sums
because a few large examples make up most of the sums.

## Starting Python

A fresh Python process that imports one package and exits, 10 times per
repeat, 30 in all (`bench/scripts/cold_import.py`). numpy alone is the floor:
both packages import it.

| Package | Import, min | Import, median | Whole process, median |
|---|---:|---:|---:|
| numpy 1.26.4 alone | 0.188 s | 0.199 s | 0.252 s |
| flors 0.1.0 | 0.198 s | 0.209 s | 0.261 s |
| FloPy 3.12.0 | 1.527 s | 1.572 s | 1.733 s |

FloPy's import takes 7.5 times as long as flors' (median). Of flors' 0.209 s,
0.199 s is numpy's.

## A calibration loop

Calibration runs a model many times with one value changed each time, so the
work around MODFLOW 6 is paid on every run. `bench/scripts/calib_loop.py` takes
`ex-gwf-twri01` (5 layers of 15 by 15 cells), loads it once, and then 50 times:
scales the hydraulic conductivity of layer 1, writes the simulation, runs
MODFLOW 6 and reads the heads of the last time. Each tool runs in a fresh
process; the time is that process's wall time from start to exit, with
nothing left out: Python start-up and imports are included.

- **FloPy**: a Python script with FloPy 3.12.0.
- **flors from Python**: the same script with `import flors as flopy`.
- **flors from Rust**: the same loop in Rust (`bench/calib-rs`).
- **MODFLOW 6 alone**: 50 runs of the same input with nothing else, the floor
  for any tool.

![Calibration loop](images/2_calibration_loop.png)

Fastest repeat of each tool:

| | Total | Per run | Running MODFLOW 6 | Everything else |
|---|---:|---:|---:|---:|
| FloPy 3.12.0 | 11.89 s | 238 ms | 6.83 s (57%) | 5.06 s |
| flors from Python | 7.04 s | 141 ms | 5.53 s (79%) | 1.51 s |
| flors from Rust | 4.84 s | 97 ms | 3.75 s (77%) | 1.10 s |
| MODFLOW 6 alone | 4.49 s | 90 ms | 4.49 s (100%) | 0 |

The whole loop is 1.7 times faster with flors from Python and 2.5 times faster
with flors from Rust. The work outside MODFLOW 6 is 3.4 times and 4.6 times
smaller. Per run, writing the simulation took 47 ms with FloPy, 9 ms with flors
from Python and 10 ms from Rust; reading the heads took 14 ms, 11 ms and 11 ms.

Medians of the three repeats: FloPy 20.64 s, flors from Python 7.19 s, flors
from Rust 5.62 s, MODFLOW 6 alone 4.60 s. FloPy's median is far from its
minimum because its import inside the loop took 10.4 s in repeat 1 and 9.6 s in
repeat 3, against 1.6 s in repeat 2. In repeats 1 and 3 the loop came straight
after the 11-minute flors step; in repeat 2 FloPy had just been imported 113
times. The cause was not looked into further.

The time spent running MODFLOW 6 differs between the tools although the
program and its input are the same: 3.75 s when flors starts it from Rust, 4.49
s when Python's `subprocess` starts it, 5.53 s from the flors Python package and
6.83 s from FloPy's `run_simulation`. This is the cost of starting a process
and waiting for it, and it was not looked into further.

All three tools gave the same heads in every run of every repeat (see
[validation.md](validation.md)).

## Earlier numbers

`bench/README.md` kept timings from the golden run of 22 December 2026, made
while the machine ran other MODFLOW 6 jobs. Those runs took longer on both
sides (FloPy's import alone took 4.19 s at the median inside the jobs) and are
replaced by the numbers on this page.

## Not measured

- Other machines and operating systems. Every number here is from one Windows
  11 laptop.
- Larger models than the 113 examples, and many runs at once.
- The flors Python package on all 113 examples: it was timed only in the
  calibration loop and the import.
- MODFLOW 6 as a library inside the same process (libmf6), which would remove
  the start of a new mf6 process on every run: not built yet.

## Repeat the measurement

See [bench/README.md](../bench/README.md). The raw timings are in
`bench/results/runs/`, and the numbers behind the charts in
`bench/results/summary.json` and `docs/images/summary.json`.
