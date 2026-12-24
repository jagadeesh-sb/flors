# flors

A Rust library that builds, loads, writes and runs MODFLOW 6 simulations and
reads their output, with a Python package that keeps the names of FloPy 3.12.0,
so a MODFLOW 6 script can switch from FloPy by changing its import. Every
package is driven by the 130 definition files that ship with MODFLOW 6.8.2, the
same files FloPy generates its package classes from. flors covers MODFLOW 6
only, and only part of what FloPy does ([pm/parity.md](pm/parity.md) lists it
feature by feature).

flors is not an official USGS product, and it is not part of FloPy or MODFLOW 6.
It is tested against both. Version 0.1.0 is not released yet.

## At a glance

Measured on 22 and 23 December 2026 against FloPy 3.12.0 and MODFLOW 6.8.2, on
one Windows 11 laptop (Intel Core i7-13620H, 16 logical CPUs, 23.6 GiB RAM),
fastest of three repeats ([performance](docs/performance.md),
[validation](docs/validation.md)):

| | FloPy 3.12.0 | flors |
|---|---:|---:|
| Load all 113 official MODFLOW 6 examples | 142.3 s | 9.63 s |
| Write them | 123.6 s | 7.53 s |
| Read every output file (685 files) | 127.3 s | 23.52 s |
| Import in a fresh Python process (median of 30) | 1.572 s | 0.209 s |
| Calibration loop, 50 runs of `ex-gwf-twri01` | 11.89 s | 7.04 s from Python, 4.84 s from Rust |
| Examples whose output equals the original run, bit for bit | 113 of 113 | 113 of 113 |
| Output series equal to FloPy's, bit for bit | | 3,531 of 3,531 |
| Input numbers equal to the original after loading and writing | | 17,107,776, 0 differ |

Loading is 14.8 times faster than FloPy, writing 16.4 times and reading the
output 5.4 times. MODFLOW 6 itself is the same program on both sides and takes
the same time (1916 s and 1871 s summed over the examples); flors does not make
it faster. So on the examples the whole cycle of load, write, run and read is
1.2 times faster, and the calibration loop, where the work around MODFLOW 6 is
paid on every run, is 1.7 times faster from Python and 2.5 times from Rust.

![How many times faster flors is than FloPy, step by step](docs/images/1_times_faster.png)

## Documentation

[White paper (PDF)](docs/flors-white-paper.pdf) ·
[Inputs](docs/inputs.md) ·
[Outputs](docs/outputs.md) ·
[Python](docs/python.md) ·
[Architecture and modules](docs/architecture.md) ·
[Differences from FloPy](docs/differences.md) ·
[Validation](docs/validation.md) ·
[Performance](docs/performance.md) ·
[Benchmarks](bench/README.md) ·
[Parity with FloPy](pm/parity.md) ·
[Contributing](CONTRIBUTING.md) ·
[Changelog](CHANGELOG.md)

## Agreement with FloPy

`python scripts/golden.py` takes each of the 113 examples that ship with
MODFLOW 6.8.2 (198 simulation folders) through FloPy 3.12.0: load, write, run
MODFLOW 6, and read every output file with FloPy's readers. It keeps a hash of
every output series and a cached run of the untouched example.
`cargo test --release --test golden` then loads, writes and runs each example
with flors and checks three things:

- every output file of the flors-written input equals the original run's, byte
  for byte: 113 of 113 examples, 685 of 685 files;
- every series flors reads equals the series FloPy read from its own run: 3,531
  of 3,531;
- every number of the input FloPy wrote, loaded by flors, equals the original
  input: 17,107,776 exact, 0 equal only after FloPy's rounding, 0 different.

The test ran in each of the three timed repeats and printed the same counts each
time (`bench/results/runs/r*/golden.log`). Planted faults (a changed reference
hash, a changed input number, lost rows, packages and words) check that each
comparison can fail. The Python package has its own tests against FloPy on five
examples: 212 passed. An independent review of the code found 36 issues; 35 are fixed (33 with a test that failed first, 2 in doc comments), and 1 is fixed only in part (Python column names for MAW, SFR and LAK; the rest is listed as not built).

All of this ran on Windows 11. The CI workflow (`.github/workflows/ci.yml`) has run on
ubuntu-latest and windows-latest since pull request #6: the Rust tests, the golden subset
its three `--only` filters pick, and the Python tests (212 passed on Linux on 23 December
2026). macOS has not been tried.

## Quick start

### Rust

flors is not on crates.io yet ([docs/release.md](docs/release.md) has the release
steps), so add it as a git dependency:

```toml
[dependencies]
flors = { git = "https://github.com/jagadeesh-sb/flors" }
```

Load an official example, double the hydraulic conductivity, write, run and read
one head:

```rust
use flors::{load_simulation, Array};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let examples = std::env::var("FLORS_EXAMPLES")?;
    let mf6 = std::env::var("FLORS_MF6")?;
    let mut sim = load_simulation(format!("{examples}/ex-gwf-twri01"))?;
    let gwf = sim.get_model_mut("ex-gwf-twri01").ok_or("no model")?;
    let n = 5 * 15 * 15;
    let npf = gwf.get_package_mut("npf").ok_or("no NPF")?;
    let k = npf.get_array("k", n).ok_or("no K")?;
    npf.set("k", Array::Values(k.iter().map(|v| v * 2.0).collect()))?;

    sim.set_sim_path("twri01_k2");
    sim.write()?;
    assert!(sim.run(&mf6)?, "MODFLOW 6 did not finish normally");
    let heads = sim.model_output("ex-gwf-twri01").ok_or("no output")?.head()?;
    let h = heads.get_data_last()?;
    println!("head in layer 1, row 8, column 8: {:.4}", h.get(0, 7, 7));
    Ok(())
}
```

Run on 23 December 2026 with MODFLOW 6.8.2, it printed
`head in layer 1, row 8, column 8: 45.5260`. Three longer programs are in
[examples/](examples): `build_and_run` builds a model from nothing,
`load_edit_run` loads and changes one, and `read_outputs` reads every kind of
output file (`cargo run --release --example build_and_run`).

### Python

There is no release on PyPI yet. Build the wheel with Rust (stable), numpy and
maturin:

```bash
python -m pip install maturin
cd crates/flors-py
python -m maturin build --release
python -m pip install --force-reinstall ../../target/wheels/flors-0.1.0-cp310-abi3-win_amd64.whl
```

The wheel uses Python's stable ABI (abi3), so one wheel per platform is tagged for
CPython 3.10 and newer; its name ends in your platform, `win_amd64` on Windows x64.

Then a FloPy script runs with one line changed:

```python
import os

import flors as flopy  # was: import flopy

examples, mf6 = os.environ["FLORS_EXAMPLES"], os.environ["FLORS_MF6"]

sim = flopy.mf6.MFSimulation.load(sim_ws=f"{examples}/ex-gwf-twri01", exe_name=mf6)
gwf = sim.get_model()
gwf.npf.k.set_data(gwf.npf.k.array * 2.0)
sim.set_sim_path("twri01_k2")
sim.write_simulation()
ok, _ = sim.run_simulation()
h = flopy.utils.HeadFile("twri01_k2/ex-gwf-twri01.hds").get_data()
print(f"head in layer 1, row 8, column 8: {h[0, 7, 7]:.4f}")
```

Run on 23 December 2026 with the wheel built from this branch, and again with
`import flopy` (FloPy 3.12.0), both printed `45.5260`. The head files of the
two runs, and of the Rust program above, are equal in all 1,125 values. Only the
Windows x64 abi3 wheel has been built and tested, on CPython 3.12 (the 212 Python tests
passed on the abi3 wheel on 24 December 2026). CI builds and smoke-tests wheels for
Linux x86_64 and macOS arm64 and x86_64 too, but those jobs have not run yet.

## Not built yet

- Generated typed structs per package. Names are checked when the program runs,
  against the definition files, not when it compiles.
- Running MODFLOW 6 as a library (libmf6) in the same process. Every run starts
  a new `mf6` process.
- Building a simulation from nothing in Python: `MFSimulation()` raises
  `NotImplementedError`. Load one, or build it in Rust.
- Postprocessing, FloPy's Python `ZoneBudget` class (zone budgets with zbud6,
  `ZoneBudget6`, are built), MODPATH, Gridgen and Triangle wrappers, PRT track
  readers, external and binary array writing, and the model `output` accessor in
  Python. [pm/parity.md](pm/parity.md) and
  [crates/flors-py/README.md](crates/flors-py/README.md) have the full lists.
- A release on crates.io or PyPI.

Out of scope: plotting, export (NetCDF, shapefiles, VTK), and models other than
MODFLOW 6 (MODFLOW-2005, MODFLOW-USG, MT3D, SEAWAT). FloPy does these.

## How to cite

Please cite the software ([CITATION.cff](CITATION.cff)) and the FloPy and
MODFLOW 6 work it is tested against:

Gaddam, S. J. and Chitimireddy, S. (2026). flors: MODFLOW 6 model building,
loading, writing and output reading in Rust, with a FloPy-like Python package.
Version 0.1.0. Smart Bhujal (Piezoline Technologies Pvt. Ltd.).
https://github.com/jagadeesh-sb/flors

Bakker, M., Post, V., Langevin, C. D., Hughes, J. D., White, J. T., Starn, J. J.
and Fienen, M. N. (2016). Scripting MODFLOW model development using Python and
FloPy. Groundwater, 54(5), 733-739. https://doi.org/10.1111/gwat.12413

Hughes, J. D., Langevin, C. D., Paulinski, S. R., Larsen, J. D. and Brakenhoff,
D. (2024). FloPy workflows for creating structured and unstructured MODFLOW
models. Groundwater, 62(1), 124-139. https://doi.org/10.1111/gwat.13327

Langevin, C. D., Hughes, J. D., Banta, E. R., Niswonger, R. G., Panday, S. and
Provost, A. M. (2017). Documentation for the MODFLOW 6 Groundwater Flow Model.
U.S. Geological Survey Techniques and Methods, book 6, chap. A55.
https://doi.org/10.3133/tm6A55

## Licence

Apache License 2.0 (see [LICENSE](LICENSE)).

The MODFLOW 6 definition files embedded in the library are a work of the U.S.
Geological Survey; [NOTICE](NOTICE) gives their source and licence and lists the
places where flors repeats FloPy's arithmetic.
