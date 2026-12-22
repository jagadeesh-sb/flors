//! Faults found in review of the core library. Each test failed before its fix.
use flors::load::parse_package;
use flors::{load_simulation, Array, CellBudgetFile, HeadFile, Package, Tok, Value};
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("flors_review_core").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn parse(component: &str, text: &str, dir: &Path) -> Result<Package, flors::Error> {
    parse_package(component, "p.txt", text, dir, Some(3))
}

const WEL: &str = "BEGIN options\nEND options\nBEGIN dimensions\n MAXBOUND 2\nEND dimensions\n\
BEGIN period 1\n 2 3 4 -1.0E+04\nEND period\nBEGIN period  HEADER\n 2 3 4 -3.5E+04\n 2 8 4 -3.5E+04\nEND period\n";

fn wel(header: &str) -> String {
    WEL.replace("HEADER", header)
}

#[test]
fn period_header_with_comment_or_leading_zero_is_indexed() {
    for h in ["2  # wells at full rate", "02", "2"] {
        let p = parse("gwf-wel", &wel(h), Path::new(".")).unwrap();
        assert_eq!(p.indices("period"), [1, 2], "{h}");
        let d = p.get_period_dict("stress_period_data");
        assert_eq!(d.keys().copied().collect::<Vec<_>>(), [0, 1], "{h}");
        assert_eq!(p.active_rows("stress_period_data", 2).unwrap().len(), 2);
        let text = p.render();
        let (one, two) = (text.find("BEGIN period  1"), text.find("BEGIN period  2"));
        assert!(
            one.unwrap() < two.unwrap(),
            "{h}: period 2 written first\n{text}"
        );
    }
}

#[test]
fn set_in_replaces_a_loaded_period_with_a_comment() {
    let mut p = parse("gwf-wel", &wel("2  # full rate"), Path::new(".")).unwrap();
    let half = vec![vec![Tok::Cell(vec![1, 2, 3]), Tok::Num(-1.75e4)]];
    p.set_in(2, "stress_period_data", Value::Rows(half.clone()))
        .unwrap();
    assert_eq!(p.render().matches("BEGIN period").count(), 2);
    assert_eq!(p.get_rows_in(2, "stress_period_data"), Some(half));
}

/// The listing's WEL rate per period after a load and write with no edits. Needs FLORS_MF6
/// and the official examples.
#[test]
fn loaded_and_written_wel_keeps_period_one_in_mf6() {
    let (Ok(mf6), Some(ex)) = (std::env::var("FLORS_MF6"), examples()) else {
        eprintln!("FLORS_MF6 or the examples folder missing; skipping");
        return;
    };
    let src = scratch("bcf2ss_src");
    for e in std::fs::read_dir(ex.join("ex-gwf-bcf2ss-p01a")).unwrap() {
        let e = e.unwrap();
        std::fs::copy(e.path(), src.join(e.file_name())).unwrap();
    }
    std::fs::write(src.join("ex-gwf-bcf2ss.wel"), wel("2  # full rate")).unwrap();
    let mut sim = load_simulation(&src).unwrap();
    let out = scratch("bcf2ss_out");
    sim.set_sim_path(&out);
    sim.write().unwrap();
    assert!(sim.run(&mf6).unwrap());
    let lst = std::fs::read_to_string(out.join("ex-gwf-bcf2ss.lst")).unwrap();
    let rates: Vec<&str> = lst
        .lines()
        .filter(|l| l.trim_start().starts_with("WEL ="))
        .filter_map(|l| l.split_whitespace().nth(5))
        .collect();
    assert_eq!(rates, ["0.0000", "10000.0000", "0.0000", "70000.0000"]);
}

fn examples() -> Option<PathBuf> {
    let def = r"D:\Inbox\Research\output\modflow-tutorials\_mf6\mf6.8.2_win64\examples";
    let p = PathBuf::from(std::env::var("FLORS_EXAMPLES").unwrap_or(def.into()));
    p.join("runall.bat").exists().then_some(p)
}

const SFR: &str = "BEGIN dimensions\n NREACHES 2\nEND dimensions\nBEGIN packagedata\n\
  1  1 1 1  4500.0  12.0  8.7E-04  1093.0  3.0  3.0E-05  0.03  1  1.0  0\n\
  2  0 0 0  7000.0  12.0  8.7E-04  1088.0  3.0  RHK  0.03  1  1.0  0\nEND packagedata\n";

#[test]
fn unconnected_reach_takes_all_three_cell_words() {
    let p = parse("gwf-sfr", &SFR.replace("RHK", "3.0E-05"), Path::new(".")).unwrap();
    let rows = p.get_rows("packagedata").unwrap();
    assert_eq!(
        rows[1][2],
        Tok::Num(7000.0),
        "rlen of the unconnected reach"
    );
    assert_eq!(rows[1][9], Tok::Int(1), "ncon");
    let p = parse("gwf-sfr", &SFR.replace("RHK", "1"), Path::new(".")).unwrap();
    let rows = p.get_rows("packagedata").unwrap();
    assert_eq!(
        rows[1][2],
        Tok::Num(7000.0),
        "rlen when the shifted words still parse"
    );
    let text = p.render();
    assert!(text.contains("  2 0 0 0 7000.0 12.0"), "{text}");
    assert_eq!(parse("gwf-sfr", &text, Path::new(".")).unwrap(), p);
}

fn dis() -> Package {
    let mut p = Package::new("gwf-dis", "m.dis").unwrap();
    p.set("nlay", 2i64).unwrap().set("nrow", 1i64).unwrap();
    p.set("ncol", 2i64).unwrap();
    p
}

#[test]
fn set_array_layer_keeps_integer_arrays_integer() {
    let mut p = dis();
    p.set("idomain", Array::Ints(vec![1, 1, 1, 1])).unwrap();
    p.set_array_layer("idomain", 0, 2, 2, Array::Ints(vec![0, 1]))
        .unwrap();
    let text = p.render();
    assert!(!text.contains("FACTOR  1.0"), "{text}");
    let back = parse("gwf-dis", &text, Path::new(".")).unwrap();
    assert_eq!(back.get_array("idomain", 4), Some(vec![0.0, 1.0, 1.0, 1.0]));
    let mut q = dis();
    q.set_array_layer("idomain", 1, 2, 2, Array::ConstInt(1))
        .unwrap();
    let text = q.render();
    assert!(text.contains("CONSTANT  0\n"), "{text}");
    parse("gwf-dis", &text, Path::new(".")).unwrap();
}

#[test]
fn real_values_are_refused_for_integer_arrays() {
    let mut p = dis();
    assert!(p.set("idomain", Array::Values(vec![0.5, 1.5])).is_err());
    assert!(p.set("idomain", Array::Const(1.0)).is_err());
    let real_layer = Array::Layered(vec![Array::ConstInt(1), Array::Const(1.5)]);
    assert!(p.set("idomain", real_layer).is_err());
    assert!(p.set("idomain", Array::ConstInt(1)).is_ok());
    assert!(
        p.set("botm", Array::ConstInt(-10)).is_ok(),
        "whole numbers fit reals"
    );
}

#[test]
fn time_array_series_keeps_its_time_order() {
    let text = "BEGIN attributes\n NAME s\n METHOD linear\nEND attributes\n\
BEGIN time 0.0\n CONSTANT 1.0\nEND time\nBEGIN time 5\n CONSTANT 2.0\nEND time\n\
BEGIN time 10.0\n CONSTANT 3.0\nEND time\n";
    let out = parse("utl-tas", text, Path::new(".")).unwrap().render();
    let at = |t: &str| out.find(&format!("BEGIN time  {t}\n")).unwrap();
    assert!(at("0.0") < at("5") && at("5") < at("10.0"), "{out}");
}

#[test]
fn binary_list_period_is_not_answered_with_the_previous_rows() {
    let text = "BEGIN dimensions\n MAXBOUND 1\nEND dimensions\nBEGIN period 1\n 1 1 1 -10.0\n\
END period\nBEGIN period 2\n OPEN/CLOSE w2.bin (BINARY)\nEND period\n";
    let p = parse("gwf-wel", text, Path::new(".")).unwrap();
    assert!(p.active_rows("stress_period_data", 1).is_some());
    assert_eq!(p.active_rows("stress_period_data", 2), None);
    assert_eq!(p.active_rows("stress_period_data", 3), None);
    assert!(p.external_in(2).is_some());
}

#[test]
fn missing_open_close_files_are_named() {
    let dir = scratch("missing");
    let list = "BEGIN dimensions\n MAXBOUND 1\nEND dimensions\nBEGIN period 1\n OPEN/CLOSE wells_sp1.txt\nEND period\n";
    let e = parse("gwf-wel", list, &dir).unwrap_err().to_string();
    assert!(e.contains("wells_sp1.txt") && e.contains("p.txt"), "{e}");
    for tail in ["", "  (BINARY)"] {
        let arr = format!("BEGIN griddata\n k\n  OPEN/CLOSE k_layer1.txt{tail}\nEND griddata\n");
        let e = parse("gwf-npf", &arr, &dir).unwrap_err().to_string();
        assert!(e.contains("k_layer1.txt") && e.contains("p.txt"), "{e}");
    }
}

#[test]
fn set_and_set_in_check_whether_the_block_is_indexed() {
    let mut w = Package::new("gwf-wel", "m.wel").unwrap();
    let rows = Value::Rows(vec![vec![Tok::Cell(vec![0, 0, 0]), Tok::Num(-1.0)]]);
    assert!(w.set("stress_period_data", rows.clone()).is_err());
    assert!(w.set_in(1, "stress_period_data", rows).is_ok());
    assert!(w.set("print_input", true).is_ok());
    let mut d = dis();
    assert!(d.set_in(3, "nlay", 2i64).is_err());
    assert!(!d.render().contains("BEGIN dimensions  3"));
}

#[test]
fn non_finite_numbers_are_refused() {
    // The loader reads no `NaN` or `inf`, so a package holding one would not load back.
    let text = "BEGIN griddata\n k\n  INTERNAL FACTOR 1.0\n  1.0 NaN inf\nEND griddata\n";
    assert!(parse("gwf-npf", text, Path::new(".")).is_err());
    let mut p = Package::new("gwf-npf", "m.npf").unwrap();
    assert!(p.set("k", Array::Values(vec![1.0, f64::NAN])).is_err());
    assert!(p.set("k", Array::Values(vec![1.0, f64::INFINITY])).is_err());
    assert!(p.set("k", Array::Const(f64::NAN)).is_err());
    assert!(p.set("k", Array::Values(vec![1.0, 2.0])).is_ok());
    let mut ims = Package::new("sln-ims", "m.ims").unwrap();
    assert!(ims.set("outer_dvclose", f64::NAN).is_err());
    let mut w = Package::new("gwf-wel", "m.wel").unwrap();
    let rows = Value::Rows(vec![vec![
        Tok::Cell(vec![0, 0, 0]),
        Tok::Num(f64::INFINITY),
    ]]);
    assert!(w.set_in(1, "stress_period_data", rows).is_err());
}

fn header(ncol: i32, nrow: i32) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(1i32.to_le_bytes());
    b.extend(1i32.to_le_bytes());
    b.extend(1f64.to_le_bytes());
    b.extend(1f64.to_le_bytes());
    b.extend(b"            HEAD");
    for v in [ncol, nrow, 1] {
        b.extend(v.to_le_bytes());
    }
    b
}

#[test]
fn huge_binary_headers_are_errors_not_panics() {
    let e = HeadFile::from_bytes(header(i32::MAX, i32::MAX)).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::InvalidData);
    let dir = scratch("binary");
    let mut b = header(100_000, 100_000);
    b.extend(100_000i32.to_le_bytes());
    std::fs::write(dir.join("k.bin"), b).unwrap();
    let arr = "BEGIN griddata\n k\n  OPEN/CLOSE k.bin (BINARY)\nEND griddata\n";
    let e = parse("gwf-npf", arr, &dir).unwrap_err().to_string();
    assert!(e.contains("k.bin"), "{e}");
    for (imeth, extra) in [(1, vec![]), (6, vec![i32::MIN])] {
        let e = CellBudgetFile::from_bytes(budget(imeth, &extra)).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::InvalidData, "imeth {imeth}");
    }
}

/// A budget record header claiming a huge array (imeth 1), or a list (imeth 6) whose
/// naux + 1 in `extra` is the lowest i32.
fn budget(imeth: i32, extra: &[i32]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(1i32.to_le_bytes());
    b.extend(1i32.to_le_bytes());
    b.extend(b"    FLOW-JA-FACE");
    for v in [i32::MAX, i32::MAX, -i32::MAX, imeth] {
        b.extend(v.to_le_bytes());
    }
    for _ in 0..3 {
        b.extend(1f64.to_le_bytes());
    }
    if imeth == 6 {
        b.extend([b' '; 64]);
    }
    for v in extra {
        b.extend(v.to_le_bytes());
    }
    b
}
