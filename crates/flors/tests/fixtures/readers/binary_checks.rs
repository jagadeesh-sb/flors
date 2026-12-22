//! Comparisons of the binary readers (arrays and budgets) with the FloPy fixtures.
use crate::json::J;
use crate::support::*;
use flors::{CellBudgetFile, HeadFile, Selection};
use std::path::Path;

pub fn check_head(ws: &Path, j: &J, t: &mut Tally) {
    let f = HeadFile::open(ws.join(j.get("file").s())).unwrap();
    let name = j.get("file").s();
    t.eq("records", f.len(), j.get("len").u());
    t.eq(
        "shape",
        (f.nlay(), f.nrow(), f.ncol()),
        (j.get("nlay").u(), j.get("nrow").u(), j.get("ncol").u()),
    );
    t.floats("times", f.times(), &j.get("times").floats());
    t.eq("kstpkper", f.kstpkper(), kk(j.get("kstpkper")));
    let mut w = Vec::new();
    for h in f.headers() {
        w.extend([h.kstp as u64, h.kper as u64, fw(h.pertim), fw(h.totim)]);
        w.extend([h.ncol as u64, h.nrow as u64, h.ilay as u64]);
    }
    t.eq("header hash", fnv(w), j.get("header_hash").s().to_string());
    let hdr = |h: &flors::output::LayerHeader| {
        format!(
            "{} {} {:?} {:?} {} {} {} {}",
            h.kstp, h.kper, h.pertim, h.totim, h.text, h.ncol, h.nrow, h.ilay
        )
    };
    let fx_hdr = |r: &J| {
        let a = r.arr();
        format!(
            "{} {} {:?} {:?} {} {} {} {}",
            a[0].i(),
            a[1].i(),
            a[2].f(),
            a[3].f(),
            a[4].s(),
            a[5].i(),
            a[6].i(),
            a[7].i()
        )
    };
    let n = f.len();
    for (k, r) in j.get("headers_head").arr().iter().enumerate() {
        t.eq("first headers", hdr(&f.headers()[k]), fx_hdr(r));
    }
    for (k, r) in j.get("headers_tail").arr().iter().rev().enumerate() {
        t.eq("last headers", hdr(&f.headers()[n - 1 - k]), fx_hdr(r));
    }
    let mut texts: Vec<String> = f.headers().iter().map(|h| h.text.clone()).collect();
    texts.sort();
    texts.dedup();
    t.eq("texts", texts, j.get("texts").strings());
    for (time, h) in f.times().iter().zip(j.get("by_time").arr()) {
        let r = f.get_data_totim(*time).unwrap();
        t.eq(
            &format!("{name} data at totim {time}"),
            hf(&r.data),
            h.s().to_string(),
        );
    }
    for p in j.get("by_kstpkper").arr() {
        let (s, h) = (p.arr()[0].arr(), p.arr()[1].s());
        let r = f
            .get_data_kstpkper(s[0].i() as i32, s[1].i() as i32)
            .unwrap();
        t.eq("data by kstpkper", hf(&r.data), h.to_string());
    }
    for p in j.get("by_idx").arr() {
        let r = f.get_data_idx(p.arr()[0].u()).unwrap();
        t.eq("data by idx", hf(&r.data), p.arr()[1].s().to_string());
    }
    let last = f.get_data_last().unwrap();
    t.eq("last data", hf(&last.data), j.get("last").s().to_string());
    let (k, per) = (j.get("layer").arr()[0].u(), last.nrow * last.ncol);
    t.eq(
        "one layer",
        hf(&last.data[k * per..(k + 1) * per]),
        j.get("layer").arr()[1].s().to_string(),
    );
    let first = f.get_data_totim(f.times()[0]).unwrap().data;
    t.floats(
        "first values",
        &first[..5.min(first.len())],
        &j.get("first_values").floats(),
    );
    let all = f.get_alldata(-9999.0).unwrap();
    let flat: Vec<f64> = all.iter().flat_map(|r| r.data.iter().copied()).collect();
    let shape = [all.len(), last.nlay, last.nrow, last.ncol].map(|v| v as f64);
    t.floats("alldata shape", &shape, &j.get("alldata_shape").floats());
    t.eq("alldata", hf(&flat), j.get("alldata").s().to_string());
    let ts = f.get_ts(&cells(j.get("ts_cells"))).unwrap();
    for (a, b) in ts.iter().zip(rows(j.get("ts"))) {
        t.floats("time series", a, &b);
    }
    t.eq("time series rows", ts.len(), j.get("ts").arr().len());
}

pub fn selection(args: &J) -> Selection {
    let mut s = Selection::default();
    for (k, v) in args.members() {
        match k.as_str() {
            "text" => s.text = Some(v.s().into()),
            "paknam2" => s.paknam2 = Some(v.s().into()),
            "totim" => s.totim = Some(v.f()),
            "idx" => s.idx = Some(v.u()),
            "kstpkper" => s.kstpkper = Some((v.arr()[0].i() as i32, v.arr()[1].i() as i32)),
            other => panic!("unknown query argument {other}"),
        }
    }
    s
}

pub fn check_budget(ws: &Path, j: &J, t: &mut Tally) {
    let f = CellBudgetFile::open(ws.join(j.get("file").s())).unwrap();
    t.eq("records", f.len(), j.get("len").u());
    t.eq(
        "shape",
        f.shape(),
        (j.get("nlay").u(), j.get("nrow").u(), j.get("ncol").u()),
    );
    t.floats("times", f.times(), &j.get("times").floats());
    t.eq("kstpkper", f.kstpkper(), kk(j.get("kstpkper")));
    t.eq("names", f.record_names(), j.get("names").strings());
    t.eq("paknam", f.package_names(false), j.get("paknam").strings());
    t.eq("paknam2", f.package_names(true), j.get("paknam2").strings());
    let mut w = Vec::new();
    for h in f.headers() {
        w.extend([h.kstp, h.kper, h.ncol, h.nrow, h.nlay, h.imeth].map(|v| v as i64 as u64));
        w.extend([fw(h.delt), fw(h.pertim), fw(h.totim)]);
    }
    t.eq("header hash", fnv(w), j.get("header_hash").s().to_string());
    let hdr = |h: &flors::output::BudgetHeader| {
        format!(
            "{} {} {} {} {} {} {} {:?} {:?} {:?} {} {} {} {}",
            h.kstp,
            h.kper,
            h.text,
            h.ncol,
            h.nrow,
            h.nlay,
            h.imeth,
            h.delt,
            h.pertim,
            h.totim,
            h.modelnam,
            h.paknam,
            h.modelnam2,
            h.paknam2
        )
    };
    let fx_hdr = |r: &J| {
        let a = r.arr();
        format!(
            "{} {} {} {} {} {} {} {:?} {:?} {:?} {} {} {} {}",
            a[0].i(),
            a[1].i(),
            a[2].s(),
            a[3].i(),
            a[4].i(),
            a[5].i(),
            a[6].i(),
            a[7].f(),
            a[8].f(),
            a[9].f(),
            a[10].s(),
            a[11].s(),
            a[12].s(),
            a[13].s()
        )
    };
    let n = f.len();
    for (k, r) in j.get("headers_head").arr().iter().enumerate() {
        t.eq("first headers", hdr(&f.headers()[k]), fx_hdr(r));
    }
    for (k, r) in j.get("headers_tail").arr().iter().rev().enumerate() {
        t.eq("last headers", hdr(&f.headers()[n - 1 - k]), fx_hdr(r));
    }
    for (i, r) in j.get("records").arr().iter().enumerate() {
        let a = r.arr();
        let want = (a[0].s().to_string(), a[1].u(), a[2].s().to_string());
        t.eq(
            &format!("record {i}"),
            hash_budget(&f.get_record(i).unwrap()),
            want,
        );
    }
    for (name, ids) in j.get("indices").members() {
        let got = f.get_indices(&Selection::text(name)).unwrap();
        t.eq(
            "indices",
            got,
            ids.arr().iter().map(J::u).collect::<Vec<_>>(),
        );
    }
    for q in j.get("queries").arr() {
        let got: Vec<String> = f
            .get_data(&selection(q.get("args")))
            .unwrap()
            .iter()
            .map(|d| hash_budget(d).0)
            .collect();
        t.eq(
            &format!("query {:?}", q.get("args")),
            got,
            q.get("hashes").strings(),
        );
    }
    for q in j.get("full3d").arr() {
        let v = f.full3d(q.get("idx").u(), q.get("variable").s()).unwrap();
        let v: Vec<f64> = v.iter().map(|x| x.unwrap_or(f64::NAN)).collect();
        let len: f64 = q.get("shape").floats().iter().product();
        t.eq("full3d size", v.len(), len as usize);
        t.eq("full3d", hf(&v), q.get("hash").s().to_string());
    }
    let c = cells(j.get("ts_cells"));
    for q in j.get("ts").arr() {
        let ts = f.get_ts(q.get("text").s(), &c).unwrap();
        t.eq("time series rows", ts.len(), q.get("values").arr().len());
        for (a, b) in ts.iter().zip(rows(q.get("values"))) {
            t.floats("budget time series", a, &b);
        }
    }
}
