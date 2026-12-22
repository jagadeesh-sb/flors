# Output: what flors reads

flors reads the files MODFLOW 6 writes, from their exact bytes, the way FloPy 3.12.0 reads
them. Each reader is checked against FloPy on MODFLOW 6 runs of the official examples
(`tests/readers.rs`, `tests/golden.rs`). On all 113 examples, what flors reads from the
run of its own written input equals what FloPy reads from FloPy's run in 3531 of 3531
series (runs of 22 and 23 Dec 2026, [../bench/README.md](../bench/README.md)).

## Readers

| File | flors (Rust) | FloPy 3.12.0 | What you get |
|---|---|---|---|
| Heads, concentration, temperature, drawdown (`.hds`, `.ucn`, ...) | `HeadFile`, `read_heads` | `HeadFile`, `UcnFile` | Times, (kstp, kper), one array per time; by time, by (kstp, kper), by record number, or the last; time series at cells. DIS, DISV and DISU files |
| Cell-by-cell budget (`.cbc`) | `CellBudgetFile` with `Selection` | `CellBudgetFile` | Record names, package names, times; records picked by number, time, (kstp, kper), text and package names; arrays (IMETH 1) and lists with auxiliary columns (IMETH 6); `full3d`; time series of `q` at cells |
| Binary grid (`.grb`) | `GrbFile` | `MfGrdFile` | Every entry by name, the shape, IA and JA, vertices, cell vertices, cell centres, origin, CRS text. DIS, DISV and DISU |
| Listing-file budget (`.lst`) | `ListBudget` | `Mf6ListBudget` | Incremental and cumulative budget tables by name (`WEL_IN`, `TOTAL_OUT`, `PERCENT_DISCREPANCY`, ...), times, step lengths. Volume, mass (GWT) and energy (GWE) budgets |
| Observations, CSV and binary | `ObsFile` | `Mf6Obs` | Names, times, one column per observation, the row at a time |
| Budget CSV, solver CSV | `ObsFile` | `CsvFile` | Columns by name |

Values are those MODFLOW 6 wrote: f64 for binary files, the parsed number for text
files. The places where flors deliberately gives a different answer from FloPy (for
example, the listing budget keeps f64 where FloPy keeps float32) are in
[differences.md](differences.md).

## A model's output files

`Model::output(ws)`, or `Simulation::model_output(name)`, finds a model's files from its
name file, OC and OBS packages, as FloPy's `model.output` does, and opens them:
`head()` (heads, or concentration for GWT, temperature for GWE), `budget_file()`,
`list_budget()` and `obs_file(name)`. `files()` lists every file name and `methods()`
lists FloPy's method names for the model.

From `examples/read_outputs.rs`, which loads `ex-gwf-twri01`, writes it to a new folder,
runs it and reads the results:

```rust
let name = sim.model_names()[0].clone();
let out = sim.model_output(&name).ok_or("no model")?;
println!("output files: {}", out.files().join(", "));

let heads = out.head()?;
let last = heads.get_data_last()?;
// ... print the head range

let cbc = out.budget_file()?;
println!("budget terms: {}", cbc.record_names().join(", "));
let flows = cbc.get_data(&Selection::text("FLOW-JA-FACE"))?;
// ... print the size of the last FLOW-JA-FACE record
for rec in cbc.get_data(&Selection::text("WEL"))? {
    if let BudgetData::List(l) = rec {
        let total: f64 = l.q.iter().sum();
        println!("WEL: {} wells, total rate {total}", l.node.len());
    }
}

let grb = GrbFile::open(ws.join(format!("{name}.dis.grb")))?;
let list = out.list_budget()?;
for term in ["TOTAL_IN", "TOTAL_OUT", "PERCENT_DISCREPANCY"] {
    let v = list.incremental(term).ok_or("term missing")?;
    println!("listing budget {term}, last step: {}", v[v.len() - 1]);
}
```

Lines marked `// ...` are left out here. Run with `cargo run --release --example read_outputs` on
22 Dec 2026, with MODFLOW 6.8.2, it printed:

```text
output files: ex-gwf-twri01.lst, ex-gwf-twri01.cbc, ex-gwf-twri01.hds
heads: 1 times, grid 5 x 15 x 15, last time from -15.359261767846256 to 129.8623225459396
budget terms: FLOW-JA-FACE, DATA-SPDIS, WEL, DRN, RCHA, CHD
FLOW-JA-FACE, last time: 7125 connection values
WEL: 15 wells, total rate -75
binary grid: shape Some([5, 15, 15]), 7125 connections
listing budget TOTAL_IN, last step: 157.5
listing budget TOTAL_OUT, last step: 157.5
listing budget PERCENT_DISCREPANCY, last step: -0
```

FloPy 3.12.0 read the same head range, -15.359261767846256 to 129.8623225459396, from
the head file of the untouched copy written by `examples/load_edit_run.rs`.

## Errors

The readers return `std::io::Error`. A file that is empty, cut short, or holds a header
whose sizes do not fit the file is an `InvalidData` error, never a crash
(`tests/readers.rs`, `truncated_files_are_errors`; `tests/review_core.rs`,
`huge_binary_headers_are_errors_not_panics`). Asking for a time, record or name the file does
not hold is a `NotFound` error.

## Not built yet

- Writing head and budget files, and reversing them for backward tracking (FloPy's
  `HeadFile.write`, `reverse`).
- `CellBudgetFile.get_residual`, `modelgrid=`, and IMETH 6 time series of anything but `q`.
- `MfSimulationList` (the simulation listing file: run time, iterations, memory).
- Readers for PRT track files. The golden runs compare them byte for byte without
  decoding them.
- ZoneBudget, `get_specific_discharge`, `get_structured_faceflows` and the other
  postprocessing functions.
- DataFrame results (`get_dataframe`, `get_dataframes`).

`pm/parity.md` holds the full list.
