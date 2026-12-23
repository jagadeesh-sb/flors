# Validation against MODFLOW 6 and FloPy

flors is checked by taking every official MODFLOW 6 example through flors and
through FloPy 3.12.0, running MODFLOW 6 6.8.2 on what each wrote, and comparing
every output value, and every input number, with the run of the untouched input.

## The examples

The 113 examples that ship with MODFLOW 6.8.2 (the `examples` folder of the
Windows release) hold 198 simulation folders, run in the order of the
`runall.bat` beside them, because later simulations of an example read the
outputs of earlier ones. They cover groundwater flow (GWF), transport (GWT),
energy (GWE) and particle tracking (PRT) models, on structured, vertex and
unstructured grids, with exchanges between models.

## How the comparison is done

`python scripts/golden.py` takes each example through FloPy 3.12.0 in a fresh
process: `MFSimulation.load`, `write_simulation` with `write_headers=False`, a
MODFLOW 6 run, and every output file read with FloPy's readers
(`HeadFile`, `CellBudgetFile`, `MfGrdFile`, `Mf6Obs`). Each file is cut into
series (one named sequence of values: a head file, one budget term, one grid
variable, one observation table) and each series is kept as a 64-bit FNV-1a hash
of its values with its shape, minimum, maximum and sum, in
`crates/flors/tests/golden/<example>.json`. The untouched example is run as
well, and its outputs are kept in a cache.

`cargo test --release --test golden` (`crates/flors/tests/golden.rs`) then
loads each example with flors, writes it, runs MODFLOW 6 on the written copy,
reads every output file with the flors readers and checks three things:

1. **Against MODFLOW 6's own run.** Every output file of the flors-written input
   must equal the output of the untouched input, byte for byte. Listing files
   are left out, because they hold the run's date and time.
2. **Against FloPy.** Every series flors reads must have the same hash as the
   series FloPy read from its own run.
3. **Input parity.** flors loads the input FloPy wrote and compares every number
   with the original input as flors loaded it: exact, equal only after FloPy's
   8-decimal rounding, or different.

Planted faults check that each comparison can fail: a changed reference hash
(`a_changed_reference_hash_fails`), a changed input number
(`input_parity_catches_a_changed_number`) and lost rows, packages and words
(`input_parity_catches_lost_rows_packages_and_words`).

## Results

The golden test ran once in each of the three timed repeats of 22 and 23
December 2026 (see [performance.md](performance.md)), and printed the same counts
each time. From the log of each repeat (`bench/results/runs/r*/golden.log`):

- flors equals the original run bit for bit in 113 of 113 examples, 685 of 685
  output files. Largest difference: 0.
- FloPy loads, writes and runs 113 of 113 examples, and its run equals the
  original in every output byte in 113 of 113.
- flors equals FloPy bit for bit in 113 of 113 examples: 685 of 685 files, 3531
  of 3531 series. Largest difference: 0.
- Input parity in 113 examples: 17,107,776 numbers exact, 0 equal only after
  FloPy's rounding, 0 different, 0 words different.
- One input item has no partner: `ex-gwe-geotherm` sets output control for
  periods 51 and 100 while NPER is 50, and FloPy does not write those periods.
  MODFLOW 6 never reaches them, so the outputs are the same.

![Agreement](images/4_agreement.png)

No rounding shows in the input count because the example inputs were written by
FloPy (version 3.10.0.dev5 in their headers), so their numbers already carry
FloPy's 8 decimals. Input with more digits would show rounding; the planted test
`input_parity_catches_a_changed_number` checks that the count picks it up.

## The calibration loop gives the same heads

The calibration-loop benchmark ([performance.md](performance.md)) runs 50
changed versions of `ex-gwf-twri01` through FloPy, through flors from Python and
through flors from Rust. The new hydraulic conductivity is rounded to the 9
significant digits FloPy writes, so all three hand MODFLOW 6 the same numbers.
In each of the three repeats, the heads of all 1125 cells were identical bit for
bit to FloPy's in 50 of 50 iterations, from both flors packages
(`heads_against_flopy` in `bench/results/runs/r*/calib.json`).

Without that rounding the heads differ: in a trial run of 3 iterations on 22
December 2026, flors wrote the full 17-digit conductivity, FloPy wrote 9 digits,
and the mean layer-1 head differed by up to 1.0e-4 ft (that trial's file was
not kept). Neither is wrong; they are different inputs.

## Other checks

- The Python package's tests (`crates/flors-py/tests`, five examples covering
  DIS, DISV, DISU, GWT and GWE) compare values, shapes and dtypes with FloPy
  3.12.0: 212 passed on 22 and 23 December 2026.
- An independent review of the code on those days found 36 issues; 35 are fixed (33 with a test that failed first, 2 in doc comments), and 1 is fixed only in part (Python column names for MAW, SFR and LAK; the rest is listed as not built).

## What is not checked

- Other operating systems: every run above was on Windows 11. Linux and macOS
  were not tried.
- Other versions: only MODFLOW 6.8.2 and FloPy 3.12.0.
- Models other than the 113 examples, and models built from nothing in flors
  and compared with the same model built in FloPy, apart from the cases in
  `crates/flors/tests/api.rs`.
- No continuous integration runs these checks yet; they are run by hand.

## Repeat the check

```sh
set FLORS_MF6=D:\path\to\mf6.exe
python scripts/golden.py
cargo test --release -p flors --test golden -- --nocapture
```

`scripts/golden.py` writes the references and fills the cache (12 GB for all
examples, in `%LOCALAPPDATA%\flors\golden-cache` unless `FLORS_GOLDEN_CACHE` is
set). The counts above are the last lines the Rust test prints.
