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

## Zone budgets

flors builds FloPy 3.12.0's `ZoneBudget6` for MODFLOW 6's zbud6 program
(`flors::zonebudget`; in Python `flors.ZoneBudget6` and `flors.ZoneFile6`, also as
`flors.utils.zonbud`). It writes the zone file and the zbud6 name file as FloPy writes
them, runs zbud6, and reads zbud6's CSV into FloPy's zone budget table.

- `ZoneFile6::new(izone, shape)`: one zone per cell in C order. FloPy writes one INTERNAL
  array; `layered = true` writes IZONE LAYERED with one array per layer, which FloPy does
  not write. zbud6 reads LAYERED only for DIS and DISV grids.
- `ZoneBudget6::new(name, model_ws, exe_name, extension)`, `add_zone_file`,
  `add_package("bud" | "cbc" | "grb", file)`, `write_input(line_length)`,
  `run_model(exe_name, nam_file, silent)`, and `get_budget(f, names, zones, net)`, which
  picks terms, zones and net IN minus OUT as FloPy's `get_budget` does.
- `Model::output(ws).zonebudget(izone, shape)`, as FloPy's `model.output.zonebudget`:
  zones named `zonebud` in the simulation folder with the model's budget file and, for GWF
  and GWT models, its binary grid file.
- `compute_budget()`: the zone budget computed in Rust from the budget and grid files,
  without zbud6, summed in zbud6's order (MODFLOW 6's `utils/zonebudget/src`).
- In Python, `get_budget` also takes `pivot`, and `get_dataframes` and
  `get_volumetric_budget` give FloPy's pandas tables; the record arrays have FloPy's
  dtypes under numpy 1 and numpy 2.

A run on `ex-gwf-advtidal` (DIS, 3 layers of 15 by 10 cells), one zone per layer:

```rust
let out = sim.model_output(&name).ok_or("no model")?;
let izone: Vec<i64> = (0..450).map(|i| i / 150 + 1).collect();
let mut zb = out.zonebudget(izone, vec![3, 15, 10])?.ok_or("no budget file")?;
zb.write_input(20)?;
let (ok, _) = zb.run_model(Some(zbud6), None, true)?;
let t = zb.get_budget(None, Some(&["ZONE_2"]), Some(&[Zone::Num(1), Zone::Num(3)]), true)?;
let all = zb.get_budget(None, None, None, false)?;
let run = zb.compute_budget()?;
```

Run on 24 Dec 2026 with MODFLOW 6.8.2 (printing lines left out here), it printed:

```text
zbud6 normal termination: true
net flow with zone 2, first step: ["ZONE_1", "ZONE_3"] [-74876.86871617658, 72112.02171136203]
10108 records, zones ["ZONE_1", "ZONE_2", "ZONE_3"]
computed without zbud6: 1083 rows of 32 columns
```

Checked on 24 Dec 2026 on three official examples, `ex-gwf-advtidal` (DIS),
`ex-gwf-u1disv` (DISV) and `ex-gwf-rad-disu` (DISU), two zone sets each (one with zone 0
cells and zone names): the zone and name files equal FloPy's text, line endings aside
(FloPy writes CRLF on Windows, flors LF; zbud6 reads both), zbud6's CSV and listing
files are byte for byte the same for flors' and FloPy's files, and `get_budget` equals
FloPy's element by element (`tests/zonebudget.rs`; in Python `test_zonbud.py` and
`test_zonbud_tables.py`, which also compare `get_dataframes` and `get_volumetric_budget`).
`compute_budget` gave 65064 numbers on these six runs that equal zbud6's CSV to every digit
zbud6 prints (16 significant digits); zbud6 writes no more digits, so agreement beyond
them could not be checked.

Not built yet: `ZoneBudget6.load` and `ZoneFile6.load` (reading zbud6 input back),
`export` (NetCDF), `pivot` in Rust, the Python `model.output` accessor, and `compute_budget`
in Python.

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
- FloPy's `ZoneBudget` class (zone sums in Python from a budget file),
  `get_specific_discharge`, `get_structured_faceflows` and the other postprocessing
  functions.
- DataFrame results (`get_dataframe`, `get_dataframes`) of the readers; zone budgets have
  `get_dataframes`.

`pm/parity.md` holds the full list.
