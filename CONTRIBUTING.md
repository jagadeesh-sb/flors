# Contributing

Bug reports, questions and pull requests are welcome through the issue tracker.

## Reporting a problem

Please include:

- the MODFLOW 6 input (or the smallest input that shows the problem);
- the flors call or script, what you expected and what you got;
- what FloPy 3.12.0 gives for the same input and call.

flors follows FloPy on purpose, so a result that differs from FloPy's is a bug unless it
is listed in [docs/differences.md](docs/differences.md).

## House rules

1. No em-dashes and no en-dashes anywhere: code, documentation, charts and commit
   messages.
2. Never describe something that is not built in the present tense; write "not built yet".
3. Every number in the documentation comes from a command that was run, is quoted from its
   output, and carries a date.
4. Speed claims only for what was measured, with the machine and the date. MODFLOW 6 is the
   same program on both sides; its run time is not a flors gain.
5. Charts: readable type, no overlapping labels, colour-blind safe colours, titles in plain
   words.
6. Source files at or under 400 lines; comments under 20 percent of the lines.
7. Git: Conventional Commits, one logical change per commit, files staged by path (never
   `git add -A` or `git add .`), and no commits straight to `main` or `integrate/*`.
8. Before each commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D
   warnings` with no warnings, and for code changes the Rust tests below. Python code must
   pass `ruff check`.
9. A fix comes with a test that fails before the fix. A comparison test comes with a
   planted fault that it must catch, so a check that cannot fail is found out.

## What the tests need

| Variable | What it is | Default |
|---|---|---|
| `FLORS_MF6` | The MODFLOW 6.8.2 program | none: tests that run MODFLOW 6 fail without it |
| `FLORS_EXAMPLES` | The `examples` folder of the MODFLOW 6.8.2 distribution | the `examples` folder beside `FLORS_MF6`'s `bin` folder |
| `FLORS_ZBUD6` | `tests/zonebudget.rs`: the MODFLOW 6.8.2 zbud6 program | `zbud6` beside `FLORS_MF6` (the Python tests always use that one) |
| `FLORS_ALLOW_SKIP=1` | Skip, and print, the tests that cannot run on this machine | unset: such tests fail, so a missing MODFLOW 6 cannot pass as green |
| `FLORS_EXAMPLES_ONLY=NAME` | `tests/examples.rs`: only examples whose name contains NAME | all 113 |
| `FLORS_GOLDEN_ONLY=NAME` | `tests/golden.rs`: only examples whose name contains NAME | all 113 |
| `FLORS_GOLDEN_CACHE` | Where the golden runs are kept | `%LOCALAPPDATA%\flors\golden-cache`. Set it where LOCALAPPDATA is not set (Linux): there `golden.py` falls back to `~/.cache` and the Rust test to the temporary folder, so they would not find each other's runs |
| `FLORS_BENCH_OUT` | A JSON file for flors' golden timings | not written |

MODFLOW 6.8.2 is at https://github.com/MODFLOW-ORG/modflow6/releases/tag/6.8.2. The
tests read the run order of the examples from `runall.bat`; the Linux archive has
`runall.sh` instead, which can be copied to `runall.bat` (CI does this).

## Running the tests

```sh
set FLORS_MF6=<path to mf6>
cargo test --release -p flors -- --skip every_example --test-threads=2
```

On 22 Dec 2026 this gave 91 passed, 0 failed, 4 filtered out, in 49 s, on the shared machine
described in [bench/README.md](bench/README.md). `--skip every_example` leaves out the four tests that
go through all 113 examples: `every_example_gives_identical_output` (`tests/examples.rs`)
and `every_example_against_flopy_and_the_original` (`tests/golden.rs`) run MODFLOW 6 on
every example and take long; `every_example_model_matches_flopy` and
`model_outputs_match_flopy_on_every_example` (`tests/api.rs`) load every example.

The examples in `examples/` are built by the tests; run them with
`cargo run --release --example build_and_run` (and `load_edit_run`, `read_outputs`).

## Golden runs against FloPy

`scripts/golden.py` runs FloPy 3.12.0 on the examples and saves its results as references
in `crates/flors/tests/golden/`; `tests/golden.rs` compares flors with them and with the
original run. It needs Python 3.12 with `flopy==3.12.0`; `numba` makes its hashing faster.

```sh
python scripts/golden.py --only ex-gwf-twri01 --jobs 2
set FLORS_GOLDEN_ONLY=ex-gwf-twri01
cargo test --release -p flors --test golden every_example_against_flopy_and_the_original -- --test-threads=2
```

On 22 Dec 2026, with an empty cache, the first command took 19 s and the second passed
(1 passed). A full pass over all 113 examples took 2378 s for `golden.py` alone
([bench/README.md](bench/README.md)); run it only on a machine that is not busy with other
timings, and say so with the results.

`golden.py` also rewrites `bench/results/flopy_times.json` and
`bench/results/flopy_failures.json`. Do not commit those after a partial run.

## Python package

```sh
cd crates/flors-py
python -m maturin build --release
python -m pip install --force-reinstall ../../target/wheels/<the wheel just built>
cd ../..
python -m pytest crates/flors-py/tests
```

The tests need `FLORS_MF6`, FloPy 3.12.0 and shapely. See [docs/python.md](docs/python.md).

## Following a new MODFLOW 6 or FloPy release

1. Replace `crates/flors/dfn/` with the release's `dfns` folder and note the version in
   [NOTICE](NOTICE) and `pm/decisions/0001-definition-files-drive-everything.md`.
2. Update the pinned versions in `.github/workflows/ci.yml`, `scripts/`, and the
   documentation.
3. Rerun `scripts/golden.py` on all examples and the full test suite, and record the
   counts with their date in `bench/README.md`.
4. Note the change in [CHANGELOG.md](CHANGELOG.md).

## Licence

Apache License 2.0. Contributions are accepted under the same licence.
