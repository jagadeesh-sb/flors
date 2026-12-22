//! Comparisons of the grid, listing, observation and CSV readers with the FloPy fixtures.
use crate::json::J;
use crate::support::*;
use flors::output::GrbValue;
use flors::{GrbFile, ListBudget, ObsFile};
use std::path::Path;

pub fn check_grb(ws: &Path, j: &J, t: &mut Tally) {
    let g = GrbFile::open(ws.join(j.get("file").s())).unwrap();
    t.eq("grid type", g.grid_type.as_str(), j.get("grid_type").s());
    t.eq("version", g.version as i64, j.get("version").i());
    t.eq("key count", g.entries.len(), j.get("keys").arr().len());
    for (e, k) in g.entries.iter().zip(j.get("keys").arr()) {
        let k = k.arr();
        let shape: Vec<usize> = if e.ndim == 0 {
            vec![0]
        } else {
            e.shape.clone()
        };
        let want: Vec<usize> = k[3].arr().iter().map(J::u).collect();
        t.eq(
            "definition",
            (e.key.as_str(), e.dtype.as_str(), e.ndim, shape),
            (k[0].s(), k[1].s(), k[2].u(), want),
        );
        let v = j.get("values").get(&e.key);
        match &e.value {
            GrbValue::Int(x) => t.eq(&e.key, *x as i64, v.i()),
            GrbValue::Double(x) => t.floats(&e.key, &[*x], &[v.f()]),
            GrbValue::Text(s) => t.eq(&e.key, s.as_str(), v.s()),
            GrbValue::Ints(x) => {
                let x: Vec<i64> = x.iter().map(|&i| i as i64).collect();
                t.eq(
                    &e.key,
                    (hi(&x), x.len()),
                    (v.get("hash").s().to_string(), v.get("len").u()),
                );
            }
            GrbValue::Doubles(x) => {
                t.eq(
                    &e.key,
                    (hf(x), x.len()),
                    (v.get("hash").s().to_string(), v.get("len").u()),
                );
            }
        }
    }
    t.eq("nodes", g.nodes().unwrap(), j.get("nodes").u());
    t.eq("nja", g.nja().unwrap(), j.get("nja").u());
    t.eq(
        "shape",
        g.shape().unwrap(),
        j.get("shape").arr().iter().map(J::u).collect::<Vec<_>>(),
    );
    t.eq("ia", hi(&g.ia().unwrap()), j.get("ia").s().to_string());
    t.eq("ja", hi(&g.ja().unwrap()), j.get("ja").s().to_string());
    t.eq(
        "crs",
        g.crs().map(String::from),
        j.opt("crs")
            .filter(|c| !c.is_null())
            .map(|c| c.s().to_string()),
    );
    if let Some(h) = j.opt("iavert") {
        t.eq("iavert", hi(&g.iavert().unwrap()), h.s().to_string());
        t.eq(
            "javert",
            hi(&g.javert().unwrap()),
            j.get("javert").s().to_string(),
        );
        let iverts = g.iverts().unwrap();
        let mut w: Vec<i64> = iverts.iter().map(|c| c.len() as i64).collect();
        w.extend(iverts.iter().flatten());
        t.eq("iverts", hi(&w), j.get("iverts").s().to_string());
    }
    if let Some(h) = j.opt("verts") {
        let flat: Vec<f64> = g.verts().unwrap().into_iter().flatten().collect();
        t.eq("vertices", hf(&flat), h.s().to_string());
    }
    if let Some(h) = j.opt("cellcenters") {
        let flat: Vec<f64> = g.cellcenters().unwrap().into_iter().flatten().collect();
        t.eq("cell centres", hf(&flat), h.s().to_string());
    }
}

/// FloPy keeps listing-file numbers as float32; flors keeps the printed value as f64.
pub fn f32s(v: &[f64]) -> Vec<f64> {
    v.iter().map(|&x| x as f32 as f64).collect()
}

pub fn check_list(ws: &Path, j: &J, t: &mut Tally) {
    let l = ListBudget::open(ws.join(j.get("file").s()), Some(j.get("key").s())).unwrap();
    t.eq(
        "valid",
        l.is_valid(),
        matches!(j.get("valid"), J::Bool(true)),
    );
    if !l.is_valid() {
        return;
    }
    t.eq("names", l.record_names(), j.get("names").strings());
    t.floats("times", &f32s(&l.totim), &f32s(&j.get("times").floats()));
    t.eq("kstpkper", l.kstpkper.clone(), kk(j.get("kstpkper")));
    let ne = l.entries.len();
    for (i, (inc, cum)) in rows(j.get("inc"))
        .iter()
        .zip(rows(j.get("cum")))
        .enumerate()
    {
        let head = [
            l.totim[i] as f32 as f64,
            l.kstpkper[i].0 as f64,
            l.kstpkper[i].1 as f64,
        ];
        t.floats("inc time columns", &head, &inc[..3]);
        t.floats("rates", &f32s(&l.inc[i]), &inc[3..3 + ne]);
        t.floats("tslen", &f32s(&[l.tslen[i]]), &inc[3 + ne..]);
        // FloPy never fills the tslen column of its cumulative array, so it is not compared.
        t.floats("cumulative", &f32s(&l.cum[i]), &cum[3..3 + ne]);
    }
}

pub fn check_obs(ws: &Path, j: &J, t: &mut Tally) {
    let path = ws.join(j.get("file").s());
    let binary = matches!(j.get("binary"), J::Bool(true));
    let o = if binary {
        ObsFile::read_binary(&path)
    } else {
        ObsFile::read_csv(&path)
    }
    .unwrap();
    t.eq("same as auto-detected", &ObsFile::open(&path).unwrap(), &o);
    t.eq("names", o.obsnames(), j.get("names").strings());
    t.eq("nobs", o.nobs(), j.get("nobs").u());
    t.eq("ntimes", o.ntimes(), j.get("ntimes").u());
    t.floats("times", &o.times(), &j.get("times").floats());
    for (a, b) in o.data.iter().zip(rows(j.get("data"))) {
        t.floats("observation row", a, &b);
    }
}

pub fn check_csv(ws: &Path, j: &J, t: &mut Tally) {
    let o = ObsFile::read_csv(ws.join(j.get("file").s())).unwrap();
    t.eq("columns", o.columns.clone(), j.get("columns").strings());
    t.eq("names", o.obsnames(), j.get("names").strings());
    t.eq("rows", o.data.len(), j.get("data").arr().len());
    for (a, b) in o.data.iter().zip(rows(j.get("data"))) {
        t.floats("csv row", a, &b);
    }
}
