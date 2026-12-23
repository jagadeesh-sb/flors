//! One model against FloPy's view of it: package names, modelgrid and modeltime.
use super::support::{floats, same_coords, same_hash};
use flors::sim::Model;
use flors::{ModelGrid, ModelTime};
use serde_json::Value as J;

/// Name-file packages: FloPy's package name, file name and package type, in order.
pub fn names(m: &Model, fx: &J) -> Result<(), String> {
    let want: Vec<[String; 3]> = fx["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| [0, 1, 2].map(|i| r[i].as_str().unwrap().to_string()))
        .collect();
    let names = m.package_names();
    let mut got: Vec<[String; 3]> = m
        .packages
        .iter()
        .zip(names)
        .map(|(p, n)| [n, p.fname.clone(), p.package_type().to_string()])
        .collect();
    // FloPy loads the discretisation package first and lists packages in load order.
    got.sort_by_key(|r| !matches!(r[2].as_str(), "dis" | "disv" | "disu"));
    if got != want {
        return Err(format!("names {got:?}\n FloPy {want:?}"));
    }
    Ok(())
}

fn as_f64(v: Option<&[i64]>) -> Vec<f64> {
    v.unwrap_or_default().iter().map(|x| *x as f64).collect()
}

/// Every modelgrid property the fixture holds, bit for bit.
pub fn grid(g: &ModelGrid, fx: &J) -> Result<(), String> {
    if g.grid_type() != fx["grid_type"].as_str().unwrap() {
        return Err(format!(
            "grid type {} vs {}",
            g.grid_type(),
            fx["grid_type"]
        ));
    }
    type Props = (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>);
    let (xv, yv, top, botm, idom, z): Props = match g {
        ModelGrid::Structured(s) => {
            let (xv, yv) = s.xyvertices();
            let i = as_f64(s.idomain());
            (xv, yv, s.top().into(), s.botm().into(), i, s.zcellcenters())
        }
        ModelGrid::Vertex(v) => {
            let (xv, yv) = v.xyvertices();
            let i = as_f64(v.idomain());
            let (t, b) = (v.top().into(), v.botm().into());
            (xv.concat(), yv.concat(), t, b, i, v.zcellcenters())
        }
        ModelGrid::Unstructured(u) => {
            let (xv, yv) = u.xyvertices();
            let (t, b) = (u.top().into(), u.botm().into());
            let ones = vec![1.0; u.nnodes()];
            (xv.concat(), yv.concat(), t, b, ones, u.zcellcenters())
        }
    };
    let geo = match g {
        ModelGrid::Structured(s) => s.georef(),
        ModelGrid::Vertex(v) => v.georef(),
        ModelGrid::Unstructured(u) => u.georef(),
    };
    let georef = [geo.xoff, geo.yoff, geo.angrot];
    let want = ["xoffset", "yoffset", "angrot"].map(|k| fx[k].as_f64().unwrap());
    if georef != want {
        return Err(format!("offset and rotation {georef:?}, FloPy {want:?}"));
    }
    if g.nnodes() as u64 != fx["nnodes"].as_u64().unwrap() {
        return Err(format!("nnodes {} vs {}", g.nnodes(), fx["nnodes"]));
    }
    let (xc, yc) = g.xycellcenters();
    same_coords("xcellcenters", &xc, &fx["xcellcenters"])?;
    same_coords("ycellcenters", &yc, &fx["ycellcenters"])?;
    same_coords("xvertices", &xv, &fx["xvertices"])?;
    same_coords("yvertices", &yv, &fx["yvertices"])?;
    same_hash("top", &top, &fx["top"])?;
    same_hash("botm", &botm, &fx["botm"])?;
    same_hash("idomain", &idom, &fx["idomain"])?;
    same_hash("zcellcenters", &z, &fx["zcellcenters"])?;
    same_coords("extent", &g.extent(), &fx["extent"])
}

/// Periods, steps, units, steady state and every step time.
pub fn time(t: &ModelTime, fx: &J) -> Result<(), String> {
    let nstp: Vec<f64> = t.nstp.iter().map(|n| *n as f64).collect();
    let checks = [
        ("perlen", t.perlen.clone(), floats(&fx["perlen"])),
        ("nstp", nstp, floats(&fx["nstp"])),
        ("tsmult", t.tsmult.clone(), floats(&fx["tsmult"])),
    ];
    for (what, got, want) in checks {
        if got != want {
            return Err(format!("{what} {got:?}, FloPy {want:?}"));
        }
    }
    if t.time_units != fx["time_units"].as_str().unwrap() {
        return Err(format!(
            "time units {} vs {}",
            t.time_units, fx["time_units"]
        ));
    }
    let ss: Option<Vec<bool>> = fx["steady_state"]
        .as_array()
        .map(|a| a.iter().map(|b| b.as_bool().unwrap()).collect());
    if t.steady_state != ss {
        return Err(format!("steady state {:?}, FloPy {ss:?}", t.steady_state));
    }
    let ks: Vec<f64> = t
        .kper_kstp()
        .iter()
        .flat_map(|(p, s)| [*p as f64, *s as f64])
        .collect();
    same_hash("totim", &t.totim(), &fx["totim"])?;
    same_hash("pertim", &t.pertim(), &fx["pertim"])?;
    same_hash("tslen", &t.tslen(), &fx["tslen"])?;
    same_hash("kper_kstp", &ks, &fx["kper_kstp"])
}
