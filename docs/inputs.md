# Input: what flors reads and writes

flors writes MODFLOW 6 input files and loads existing ones. Both follow the MODFLOW 6.8.2
definition files embedded in the library, so the names are MODFLOW 6's own: the variable
`k` of `gwf-npf` is set as `"k"`, the stress-period list of `gwf-wel` as
`"stress_period_data"`, and so on. The MODFLOW 6 input and output guide (`mf6io.pdf`, in
the `doc` folder of the MODFLOW 6 distribution) describes every variable.

The code on this page is taken from the programs in [../examples](../examples), which were
run with MODFLOW 6.8.2 on 22 Dec 2026:

```sh
set FLORS_MF6=<path to mf6>
set FLORS_EXAMPLES=<the examples folder of the MODFLOW 6 distribution>
cargo run --release --example build_and_run
cargo run --release --example load_edit_run
```

## Components

The 130 definition files hold 129 components (`common.dfn` is shared text). Every one can
be built, set and written; the table says which have also been run through MODFLOW 6.

| Family | Files | Run in MODFLOW 6 by the tests |
|---|---:|---|
| `sim-nam`, `sim-tdis`, `sln-ims`, `sln-ems` | 4 | All four, in the official examples |
| `gwf-*` (groundwater flow) | 33 | All but `hfb`, `gnc`, `chdg`, `welg`, `drng`, `rivg`, `ghbg` and `api` |
| `gwt-*` (solute transport) | 20 | All but `disu` and `api` |
| `gwe-*` (heat transport) | 18 | All but `disu`, `mve`, `lke`, `sfe` and `mwe` |
| `prt-*` (particle tracking) | 7 | All six packages and the name file |
| `exg-*` (exchanges) | 8 | `gwfgwf`, `gwfgwt`, `gwfgwe`, `gwtgwt` |
| `utl-*` (utilities) | 12 | `obs`, `ts`, `ats`; the others are written but have not been run |
| `chf-*`, `olf-*` (channel and overland flow) | 27 | None: FloPy 3.12.0 has no classes for them, so there is no reference to compare with |

The "run" column comes from `pm/parity.md`, which names the examples and tests.

## Building a simulation

A simulation holds TDIS, solutions, models and exchanges. Each package is created by its
type and then set variable by variable. From `examples/build_and_run.rs`:

```rust
let mut sim = Simulation::new("demo", &ws)?;
sim.tdis
    .set("time_units", "seconds")?
    .set("nper", 1i64)?
    .set(
        "perioddata",
        Value::Rows(vec![vec![Tok::Num(1.0), Tok::Int(1), Tok::Num(1.0)]]),
    )?;
sim.add_solution("ims", &["m"])?
    .set("complexity", "moderate")?
    .set("outer_dvclose", 1e-6)?
    // ... the other solver settings

let m = sim.add_model("gwf", "m")?;
m.add("dis")?
    .set("nlay", 1i64)?
    .set("nrow", nrow as i64)?
    .set("ncol", ncol as i64)?
    .set("delr", Array::Const(2000.0 / ncol as f64))?
    .set("delc", Array::Const(1000.0 / nrow as f64))?
    .set("top", Array::Const(0.0))?
    .set("botm", Array::Const(-30.0))?;
m.add("npf")?
    .set("icelltype", Array::ConstInt(0))?
    .set("k", Array::Const(1e-4))?;

// Cell ids are zero-based (layer, row, column); flors writes them one-based.
let well = vec![vec![Tok::Cell(vec![0, 5, 12]), Tok::Num(-0.005)]];
m.add("wel")?
    .set_in(1, "stress_period_data", Value::Rows(well))?;
// ... IC, CHD, RCHA and OC are added the same way

sim.write()?;
if !sim.run(&mf6)? {
    return Err(format!("MODFLOW 6 did not finish normally; see {}", ws.display()).into());
}
```

Lines marked `// ...` are left out here. It prints
`head in the well cell (layer 1, row 6, column 13): -4.609678444852525`, the head FloPy
3.12.0 gives for the same model.

## Values

| Rust value | Definition kind | Written as |
|---|---|---|
| `true` (`Value::Flag`) | `keyword` | The keyword in capitals, e.g. `SAVE_FLOWS`; `false` writes nothing |
| `3i64` (`Value::Int`) | `integer` | `NLAY 3` for a tagged variable |
| `1e-6` (`Value::Num`) | `double precision` | The shortest text that reads back to the same bits: `1e-6`, `0.0001` |
| `"moderate"` (`Value::Str`) | `string` | The word, quoted when it is empty or holds blanks, commas or tabs |
| `Array::Const(v)`, `Array::ConstInt(i)` | `readarray` | `CONSTANT v` |
| `Array::Values(vec)`, `Array::Ints(vec)` | `readarray` | `INTERNAL FACTOR 1.0`, then the values, at most 10 per line; for DIS each grid row starts a new line |
| `Array::Layered(vec)` | `readarray` with `layered true` | `LAYERED`, then one control record per layer |
| `Value::Record(toks)` | `record` | One line, e.g. `HEAD FILEOUT m.hds` |
| `Value::Rows(rows)` | `recarray` | One row per line |

Tokens in records and rows are `Tok::Int`, `Tok::Num`, `Tok::Str` and `Tok::Cell`. A
`Tok::Cell` holds a zero-based cell id with 3 numbers for DIS, 2 for DISV and 1 for DISU,
and is written one-based, as FloPy does.

Setting checks the name and the kind against the definition and returns an `Error` when
they do not fit: `UnknownVariable` (with the names the component has), `WrongKind`,
`RecordMember` (a member of a record set on its own), `WrongBlock` (`set` used for a
numbered block, or `set_in` for one that is not). NaN and infinity are refused.

## Setters and getters

| Call | What it does | FloPy |
|---|---|---|
| `set(name, v)`, `get(name)` | A variable of a block without a number (options, dimensions, griddata) | `pkg.name.set_data`, `get_data` |
| `set_in(kper, name, v)`, `get_in(kper, name)` | A variable of a numbered block; `kper` is one-based | `stress_period_data={kper - 1: ...}` |
| `get_int`, `get_f64`, `get_str`, `get_flag` | Typed scalars | `get_data()` |
| `get_array(name, n)` | An array as `n` numbers, constants repeated, FACTOR applied | `.array` |
| `get_array_layer`, `set_array_layer` | One layer of an array | `get_data(layer=...)`, `set_data(..., layer=...)` |
| `get_period_dict`, `set_period_dict` | List rows keyed by zero-based period | `stress_period_data.get_data()`, `set_data(dict)` |
| `append_rows_in(kper, name, rows)` | Adds rows to a period | `append_data` |
| `active_rows(name, kper)` | The rows MODFLOW 6 uses in a period, filled forward | |
| `set_record(name, values)`, `set_records_in(kper, name, rows)` | Records with the definition's keywords added: `["m.hds"]` becomes `HEAD FILEOUT m.hds` | `head_filerecord=["m.hds"]`, `saverecord=[("HEAD", "ALL")]` |
| `add_continuous(file, binary, rows)` | An OBS `continuous` block with its FILEOUT | `continuous={file: rows}` |
| `set_at_time(t, name, v)` | A TAS `time` block at any real time | |
| `fill_defaults()` | The definition defaults FloPy writes for a bare package | FloPy fills them when a package is built without them |
| `unset(name)`, `has_data(name)` | Remove a value, or ask whether one is set | `has_data` |

`Model::add` names files `m.chd`, `m_1.chd`, ...; `Model::add_flopy` gives FloPy's file
and package names (`m.chd`, `m_0.chd`, `chd_0`, `chd_1`). See
[differences.md](differences.md).

## Loading existing input

`load_simulation(folder)` reads `mfsim.nam` and every file it leads to, by MODFLOW 6's own
reading rules ([architecture.md](architecture.md)). From `examples/load_edit_run.rs`:

```rust
let original = load_simulation(&dir)?;
let name = original.model_names()[0].clone();
let model = original.get_model(&name).ok_or("no model")?;
println!("model {name}: {}", model.package_names().join(", "));

let (nlay, ncpl) = model.layer_shape().ok_or("the model has no DIS package")?;
let mut changed = original.clone();
let npf = changed
    .get_model_mut(&name)
    .and_then(|m| m.get_package_mut("npf"))
    .ok_or("the model has no NPF package")?;
let k = npf.get_array("k", nlay * ncpl).ok_or("NPF has no K")?;
let mut layers: Vec<Array> = (0..nlay)
    .map(|l| Array::Values(k[l * ncpl..(l + 1) * ncpl].to_vec()))
    .collect();
layers[0] = Array::Values(k[..ncpl].iter().map(|v| v * 2.0).collect());
npf.set("k", Array::Layered(layers))?;
```

On `ex-gwf-twri01` it printed, on 22 Dec 2026:

```text
model ex-gwf-twri01: dis, npf, ic, chd_0, drn_0, wel_0, rcha_0, oc
K of layer 1 before: 0.001
largest head change after doubling K in layer 1: 46.983485
```

FloPy 3.12.0 read the two head files the example wrote and gave the same largest change,
46.983484801566874, and K of 0.002 in layer 1 of the changed copy.

What loading keeps:

| Input | Kept as |
|---|---|
| CONSTANT arrays | `Array::Const` or `Array::ConstInt` |
| INTERNAL arrays | The values with FACTOR applied; written back with FACTOR 1, without IPRN |
| OPEN/CLOSE arrays, text or `(BINARY)` | The file name, FACTOR, IPRN and BINARY, with the values for reading; the file is copied on write |
| OPEN/CLOSE lists | The file name; the file is copied on write. Rows of a text list are read; reading a binary list is not built yet |
| Files named with FILEIN (TS, OBS, ATS, MVR, TAS, lake and stream tables) | Child packages of the package that names them |
| Files a package reads but flors does not parse (heads of another run, NetCDF input) | The file name; the file is copied on write |
| Comments | Not kept |

`set_sim_path(folder)` moves a loaded simulation; the next `write` copies the data files
it needs into the new folder.

## Not built yet

- Writing arrays or lists to external files of flors' own choosing, text or binary
  (FloPy's `store_as_external_file`, `set_all_data_external`).
- FloPy's number formatting settings (`float_precision`, `max_columns_of_data`).
- Checks of dimensions (for example, an array of the wrong length is not refused).
- Generated typed structs per package, so that a wrong name fails when compiling.

`pm/parity.md` holds the full list.
