//! Public surface: the MODFLOW 6 input parser (`flors::load`), its getters, and the faults it
//! must refuse.
use flors::load::{load_package, parse_package};
use flors::{Array, Package, Tok, Value};
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("flors_load").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn parse(component: &str, text: &str, ncell: Option<usize>) -> Package {
    parse_package(component, "x", text, Path::new("."), ncell).unwrap()
}

fn fault(component: &str, text: &str) -> String {
    parse_package(component, "bad.txt", text, Path::new("."), Some(3))
        .unwrap_err()
        .to_string()
}

#[test]
fn comments_blank_lines_and_case_follow_mf6() {
    let text = "# header\n! bang comment\n// slash comment\n\n  begin OPTIONS\n, Save_Flows\n\t# indented\n  print_input\nEnd Options\nstray line outside blocks\n";
    let p = parse("gwf-chd", text, Some(3));
    assert_eq!(p.get("save_flows"), Some(&Value::Flag(true)));
    assert_eq!(p.get("print_input"), Some(&Value::Flag(true)));
    assert_eq!(p.get("print_flows"), None);
}

#[test]
fn numbers_read_as_fortran_reads_them() {
    let text = "BEGIN nonlinear\n OUTER_DVCLOSE 1.0D-3\n OUTER_MAXIMUM 50\nEND nonlinear\nBEGIN linear\n INNER_RCLOSE 1.5d2 STRICT\nEND linear\n";
    let p = parse("sln-ims", text, None);
    assert_eq!(p.get("outer_dvclose"), Some(&Value::Num(1e-3)));
    assert_eq!(p.get("outer_maximum"), Some(&Value::Int(50)));
    let r = p.get("rcloserecord").unwrap();
    assert_eq!(
        r,
        &Value::Record(vec![
            "INNER_RCLOSE".into(),
            Tok::Num(150.0),
            "STRICT".into()
        ])
    );
}

#[test]
fn list_rows_type_cells_aux_boundnames_and_time_series() {
    let text = "BEGIN options\n AUXILIARY conc\n BOUNDNAMES\nEND options\nBEGIN dimensions\n MAXBOUND 2\nEND dimensions\nBEGIN period 2\n 1 2 3 -5.0 0.5 'well one'\n 2,1,1 head_ts 1.0 w2\nEND period\n";
    let p = parse("gwf-chd", text, Some(3));
    assert_eq!(p.indices("period"), vec![2]);
    let rows = p.get_rows_in(2, "stress_period_data").unwrap();
    assert_eq!(
        rows[0],
        vec![
            Tok::Cell(vec![0, 1, 2]),
            Tok::Num(-5.0),
            Tok::Num(0.5),
            "well one".into()
        ]
    );
    assert_eq!(rows[1][1], Tok::Str("head_ts".into()), "time-series name");
    // A name with a blank is quoted again when written.
    assert!(p.render().contains("'well one'"), "{}", p.render());
}

#[test]
fn keystring_rows_take_their_setting_type() {
    let text = "BEGIN dimensions\n NLAKES 1\n NOUTLETS 0\nEND dimensions\nBEGIN period 1\n 1 STATUS ACTIVE\n 1 STAGE 10.5\n 1 RAINFALL rain_ts\nEND period 1\n";
    let p = parse("gwf-lak", text, Some(3));
    let rows = p.get_rows_in(1, "perioddata").unwrap();
    assert_eq!(rows[0], vec![Tok::Int(1), "STATUS".into(), "ACTIVE".into()]);
    assert_eq!(rows[1], vec![Tok::Int(1), "STAGE".into(), Tok::Num(10.5)]);
    assert_eq!(rows[2][2], Tok::Str("rain_ts".into()));
}

#[test]
fn records_sharing_a_first_keyword_are_told_apart() {
    let text = "BEGIN options\n HEAD FILEOUT m.hds\n HEAD PRINT_FORMAT COLUMNS 10 WIDTH 15 DIGITS 6 GENERAL\nEND options\nBEGIN period 1\n SAVE HEAD ALL\n PRINT BUDGET LAST\n SAVE BUDGET FREQUENCY 2\nEND period 1\n";
    let p = parse("gwf-oc", text, Some(3));
    assert!(matches!(p.get("head_filerecord"), Some(Value::Record(r)) if r.len() == 3));
    let fmt = p.get_rows("headprintrecord").unwrap();
    assert_eq!(fmt[0][3], Tok::Int(10), "COLUMNS value");
    let save = p.get_rows_in(1, "saverecord").unwrap();
    assert_eq!(save.len(), 2, "two SAVE lines");
    assert_eq!(save[1][3], Tok::Int(2));
}

#[test]
fn arrays_constant_internal_factor_layered_and_repeat_counts() {
    let text = "BEGIN dimensions\n NLAY 2\n NROW 1\n NCOL 3\nEND dimensions\nBEGIN griddata\n delr\n  INTERNAL FACTOR 2.0 IPRN 1\n  1.0 2.0\n  3.0\n delc\n  CONSTANT 5\n top\n  INTERNAL\n  3*10.0\n botm LAYERED\n  CONSTANT 0.0\n  INTERNAL FACTOR 1\n  -1 -2 -3\n idomain\n  INTERNAL\n  6*1\nEND griddata\n";
    let p = parse("gwf-dis", text, Some(3));
    assert_eq!(p.get_array("delr", 3), Some(vec![2.0, 4.0, 6.0]));
    assert_eq!(p.get_array("delc", 1), Some(vec![5.0]));
    assert_eq!(p.get_array("top", 3), Some(vec![10.0; 3]));
    assert_eq!(
        p.get_array("botm", 6),
        Some(vec![0.0, 0.0, 0.0, -1.0, -2.0, -3.0])
    );
    assert_eq!(
        p.get("idomain"),
        Some(&Value::Array(Array::Ints(vec![1; 6])))
    );
    let again = parse("gwf-dis", &p.render(), Some(3));
    assert_eq!(again, p, "write then read gives the same package");
}

#[test]
fn open_close_arrays_and_lists_stay_external() {
    let dir = scratch("open_close");
    std::fs::write(dir.join("k.txt"), "1 2\n3 4\n").unwrap();
    let mut bin = Vec::new();
    bin.extend(1i32.to_le_bytes());
    bin.extend(1i32.to_le_bytes());
    bin.extend(0f64.to_le_bytes());
    bin.extend(0f64.to_le_bytes());
    bin.extend(*b"            HEAD");
    for m in [2i32, 2, 1] {
        bin.extend(m.to_le_bytes());
    }
    for v in [7.0f64, 8.0, 9.0, 10.0] {
        bin.extend(v.to_le_bytes());
    }
    std::fs::write(dir.join("k33.bin"), &bin).unwrap();
    std::fs::write(dir.join("wel.txt"), "1 1 1 -2.5\n1 2 2 -1.0\n").unwrap();
    let npf = "BEGIN griddata\n k\n  OPEN/CLOSE k.txt FACTOR 0.5\n k33\n  OPEN/CLOSE k33.bin (BINARY)\n icelltype\n  CONSTANT 1\nEND griddata\n";
    std::fs::write(dir.join("m.npf"), npf).unwrap();
    let wel = "BEGIN dimensions\n MAXBOUND 2\nEND dimensions\nBEGIN period 1\n OPEN/CLOSE wel.txt\nEND period 1\n";
    std::fs::write(dir.join("m.wel"), wel).unwrap();
    let p = load_package("gwf-npf", &dir, "m.npf", Some(3)).unwrap();
    assert_eq!(p.get_array("k", 4), Some(vec![0.5, 1.0, 1.5, 2.0]));
    assert_eq!(p.get_array("k33", 4), Some(vec![7.0, 8.0, 9.0, 10.0]));
    let w = load_package("gwf-wel", &dir, "m.wel", Some(3)).unwrap();
    assert_eq!(
        w.get_rows_in(1, "stress_period_data").unwrap()[1][1],
        Tok::Num(-1.0)
    );
    assert_eq!(w.external_in(1).unwrap().file.fname, "wel.txt");
    let out = scratch("open_close_out");
    p.write(&out).unwrap();
    w.write(&out).unwrap();
    for f in ["k.txt", "k33.bin", "wel.txt"] {
        let (a, b) = (std::fs::read(dir.join(f)), std::fs::read(out.join(f)));
        assert_eq!(a.unwrap(), b.unwrap(), "{f} copied unchanged");
    }
    let text = std::fs::read_to_string(out.join("m.npf")).unwrap();
    assert!(text.contains("OPEN/CLOSE  k.txt  FACTOR  0.5"), "{text}");
    assert!(text.contains("OPEN/CLOSE  k33.bin  (BINARY)"), "{text}");
    let text = std::fs::read_to_string(out.join("m.wel")).unwrap();
    assert!(text.contains("OPEN/CLOSE  wel.txt"), "{text}");
}

#[test]
fn filein_packages_load_as_children() {
    let dir = scratch("children");
    let ts = "BEGIN attributes\n NAMES h1\n METHODS linear\nEND attributes\nBEGIN timeseries\n 0.0 1.0\n 10.0 2.0\nEND timeseries\n";
    std::fs::write(dir.join("a.ts"), ts).unwrap();
    std::fs::write(
        dir.join("a.obs"),
        "BEGIN continuous FILEOUT a.csv\n o1 chd 1 1 1\nEND continuous\n",
    )
    .unwrap();
    let chd = "BEGIN options\n TS6 FILEIN a.ts\n OBS6 FILEIN a.obs\nEND options\nBEGIN dimensions\n MAXBOUND 1\nEND dimensions\nBEGIN period 1\n 1 1 1 h1\nEND period 1\n";
    std::fs::write(dir.join("m.chd"), chd).unwrap();
    let p = load_package("gwf-chd", &dir, "m.chd", Some(3)).unwrap();
    let kinds: Vec<_> = p
        .children
        .iter()
        .map(|c| c.spec.component.as_str())
        .collect();
    assert_eq!(kinds, ["utl-ts", "utl-obs"]);
    let rows = p.children[0].get_rows("timeseries").unwrap();
    assert_eq!(rows[1], vec![Tok::Num(10.0), Tok::Num(2.0)]);
    let (name, header, _) = p.children[1].blocks().next().unwrap();
    assert_eq!(
        (name, header),
        ("continuous", &["FILEOUT".into(), "a.csv".into()][..])
    );
}

#[test]
fn negative_zero_keeps_its_sign() {
    let p = parse(
        "gwf-ic",
        "BEGIN griddata\n strt\n  CONSTANT -0.0\nEND griddata\n",
        Some(3),
    );
    assert!(p.render().contains("CONSTANT  -0.0"), "{}", p.render());
}

#[test]
fn array_references_and_auxiliary_arrays_survive() {
    let text = "BEGIN options\n READASARRAYS\n AUXILIARY iface\n TAS6 FILEIN r.tas\nEND options\nBEGIN period 1\n recharge TIMEARRAYSERIES rch_series\n IFACE\n  CONSTANT 6\nEND period 1\n";
    let p = parse("gwf-rcha", text, Some(3));
    let r = p.get_in(1, "recharge").unwrap();
    assert_eq!(
        r,
        &Value::Record(vec!["TIMEARRAYSERIES".into(), "rch_series".into()])
    );
    assert_eq!(p.get_array_in(1, "iface", 2), Some(vec![6.0, 6.0]));
    let text = p.render();
    assert!(
        text.contains("recharge  TIMEARRAYSERIES rch_series"),
        "{text}"
    );
    assert!(text.contains("iface\n    CONSTANT  6"), "{text}");
    let nc = parse(
        "gwf-npf",
        "BEGIN griddata\n k NETCDF\nEND griddata\n",
        Some(3),
    );
    assert_eq!(nc.get("k"), Some(&Value::Record(vec!["NETCDF".into()])));
}

#[test]
fn time_array_series_blocks_hold_bare_arrays() {
    let text = "BEGIN attributes\n NAME rch_series\n METHOD linear\nEND attributes\nBEGIN time 0.0\n CONSTANT 0.001\nEND time\nBEGIN time 10.5\n INTERNAL FACTOR 2.0\n 1.0 2.0\nEND time\n";
    let p = parse("utl-tas", text, Some(3));
    let times: Vec<_> = p.blocks().filter(|b| b.0 == "time").map(|b| b.1).collect();
    assert_eq!(
        times,
        [
            &[Tok::Str("0.0".into())][..],
            &[Tok::Str("10.5".into())][..]
        ]
    );
    let (_, _, vars) = p.blocks().nth(2).unwrap();
    assert_eq!(vars[0].1, Value::Array(Array::Values(vec![2.0, 4.0])));
    assert_eq!(parse("utl-tas", &p.render(), Some(3)), p);
}

#[test]
fn mover_rows_without_model_names() {
    let text = "BEGIN dimensions\n MAXMVR 1\n MAXPACKAGES 2\nEND dimensions\nBEGIN packages\n SFR-1\n MAW-1\nEND packages\nBEGIN period 1\n MAW-1 1 SFR-1 1 FACTOR 1.0\nEND period 1\n";
    let p = parse("gwf-mvr", text, Some(3));
    let row = &p.get_rows_in(1, "perioddata").unwrap()[0];
    assert_eq!(row[1], Tok::Int(1));
    assert_eq!(row[5], Tok::Num(1.0));
}

// Planted faults: each feeds input MODFLOW 6 would refuse and requires the parser to refuse it
// too, naming the line, so the checks above are known to bite.

#[test]
fn unknown_keyword_is_refused() {
    let e = fault("gwf-chd", "BEGIN options\n SAVE_FLOWZ\nEND options\n");
    assert!(
        e.contains("bad.txt, line 2") && e.contains("SAVE_FLOWZ"),
        "{e}"
    );
}

#[test]
fn missing_end_is_refused() {
    let e = fault("gwf-chd", "BEGIN options\n SAVE_FLOWS\n");
    assert!(e.contains("line 1") && e.contains("no END"), "{e}");
    let e = fault(
        "gwf-chd",
        "BEGIN options\nBEGIN dimensions\nEND dimensions\n",
    );
    assert!(e.contains("BEGIN found before END"), "{e}");
    let e = fault("gwf-chd", "BEGIN options\nEND dimensions\n");
    assert!(e.contains("END does not name"), "{e}");
}

#[test]
fn bad_numbers_are_refused() {
    let e = fault("gwf-dis", "BEGIN dimensions\n NLAY 3.5\nEND dimensions\n");
    assert!(e.contains("line 2") && e.contains("not an integer"), "{e}");
    let e = fault(
        "sln-ims",
        "BEGIN nonlinear\n OUTER_DVCLOSE small\nEND nonlinear\n",
    );
    assert!(e.contains("not a number"), "{e}");
    let e = fault(
        "gwf-ic",
        "BEGIN griddata\n strt\n  INTERNAL\n  1.0 2.x0\nEND griddata\n",
    );
    assert!(e.contains("line 4") && e.contains("2.x0"), "{e}");
    let e = fault(
        "gwf-dis",
        "BEGIN griddata\n idomain\n  CONSTANT 1.5\nEND griddata\n",
    );
    assert!(e.contains("not an integer"), "{e}");
}

#[test]
fn unknown_block_and_bad_array_control_are_refused() {
    let e = fault("gwf-chd", "BEGIN griddata\nEND griddata\n");
    assert!(e.contains("no block called griddata"), "{e}");
    let e = fault(
        "gwf-ic",
        "BEGIN griddata\n strt\n  EVERYWHERE 1.0\nEND griddata\n",
    );
    assert!(e.contains("CONSTANT, INTERNAL or OPEN/CLOSE"), "{e}");
    let e = fault("gwf-lak", "BEGIN period 1\n 1 FLOOD 3\nEND period 1\n");
    assert!(e.contains("'FLOOD' is not a setting"), "{e}");
}
