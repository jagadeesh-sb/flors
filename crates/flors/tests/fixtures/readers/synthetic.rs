//! Small output files built byte by byte, laid out as MODFLOW 6 writes them, so the
//! planted-fault tests run without mf6.

/// A 16-character MODFLOW label, right-justified as MODFLOW 6 writes it.
fn label(text: &str) -> Vec<u8> {
    format!("{text:>16}").into_bytes()
}

fn ints(v: &[i32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn reals(v: &[f64]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// One layer record of a dependent-variable file.
pub fn head_record(
    kstp: i32,
    totim: f64,
    text: &str,
    ncol: i32,
    ilay: i32,
    vals: &[f64],
) -> Vec<u8> {
    let mut b = ints(&[kstp, 1]);
    b.extend(reals(&[totim, totim]));
    b.extend(label(text));
    b.extend(ints(&[ncol, 1, ilay]));
    b.extend(reals(vals));
    b
}

/// Two times of a two-layer, three-cell head file.
pub fn head_file() -> Vec<u8> {
    let mut b = head_record(1, 1.0, "HEAD", 3, 1, &[1.0, 2.0, 3.0]);
    b.extend(head_record(1, 1.0, "HEAD", 3, 2, &[4.0, 5.0, 6.0]));
    b.extend(head_record(2, 2.0, "HEAD", 3, 1, &[7.0, 8.0, 9.0]));
    b.extend(head_record(2, 2.0, "HEAD", 3, 2, &[-9999.0, 11.0, 12.0]));
    b
}

fn budget_header(kstp: i32, text: &str, ncol: i32, nlay: i32, imeth: i32, totim: f64) -> Vec<u8> {
    let mut b = ints(&[kstp, 1]);
    b.extend(label(text));
    b.extend(ints(&[ncol, 1, nlay, imeth]));
    b.extend(reals(&[1.0, totim, totim]));
    b
}

/// An imeth 6 record with one auxiliary column `sat`; entries are (node, node2, q, sat).
pub fn budget_list(kstp: i32, text: &str, paknam2: &str, rows: &[(i32, i32, f64, f64)]) -> Vec<u8> {
    let mut b = budget_header(kstp, text, 3, -1, 6, kstp as f64);
    for name in ["MODEL", "MODEL", "MODEL", paknam2] {
        b.extend(format!("{name:<16}").into_bytes());
    }
    b.extend(ints(&[2]));
    b.extend(format!("{:<16}", "sat").into_bytes());
    b.extend(ints(&[rows.len() as i32]));
    for &(n, n2, q, sat) in rows {
        b.extend(ints(&[n, n2]));
        b.extend(reals(&[q, sat]));
    }
    b
}

/// An imeth 1 record of three values.
pub fn budget_array(kstp: i32, text: &str, nlay: i32, vals: &[f64; 3]) -> Vec<u8> {
    let mut b = budget_header(kstp, text, 3, nlay, 1, kstp as f64);
    b.extend(reals(vals));
    b
}

/// Two time steps with STO-SS, STO-SY and a WEL list record.
pub fn budget_file() -> Vec<u8> {
    let mut b = Vec::new();
    for k in 1..=2 {
        b.extend(budget_array(k, "STO-SS", -1, &[0.5, 0.25, 0.125]));
        b.extend(budget_array(k, "STO-SY", -1, &[1.0, 2.0, 3.0]));
        b.extend(budget_list(
            k,
            "WEL",
            "WEL-A",
            &[(1, 1, -0.0, 0.1), (2, 2, 1.5, 0.2), (2, 3, 2.25, 0.3)],
        ));
    }
    b
}

/// A DISU grid file of two cells.
pub fn grb_file() -> Vec<u8> {
    let mut b = Vec::new();
    for line in ["GRID DISU", "VERSION 1", "NTXT 5", "LENTXT 100"] {
        b.extend(format!("{line:<49}\n").into_bytes());
    }
    let defs = [
        "NODES INTEGER NDIM 0 # 2",
        "NJA INTEGER NDIM 0 # 4",
        "IA INTEGER NDIM 1 3",
        "JA INTEGER NDIM 1 4",
        "TOP DOUBLE NDIM 1 2",
    ];
    for d in defs {
        b.extend(format!("{d:<99}\n").into_bytes());
    }
    b.extend(ints(&[2, 4, 1, 3, 5, 1, 2, 2, 1]));
    b.extend(reals(&[10.0, 20.0]));
    b
}

/// A binary observation file with two names and two rows.
pub fn obs_file() -> Vec<u8> {
    let mut b = format!("{:<100}", "cont double  40").into_bytes();
    b.extend(ints(&[2]));
    for n in ["H1", "H2"] {
        b.extend(format!("{n:<40}").into_bytes());
    }
    b.extend(reals(&[1.0, 10.0, 20.0, 2.0, 11.0, 21.0]));
    b
}
