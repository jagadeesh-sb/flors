// Readers and comparers for the FloPy fixtures in this folder, pulled into
// tests/grids.rs with include! so that file stays within the 400-line limit.
use flors::grid::{
    Cell2d, GridIntersect, PolygonShape, StructuredGrid, UnstructuredGrid, VertexGrid, Xy,
};
use serde_json::Value as J;

const FIXTURES: [&str; 8] = [
    "s_plain",
    "s_rot",
    "s_wide",
    "v_mesh",
    "v_rot",
    "u_layered",
    "u_varies",
    "u_rot",
];

fn load(name: &str) -> J {
    let path = format!(
        "{}/tests/fixtures/grids/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn fv(v: &J) -> Vec<f64> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}
fn uv(v: &J) -> Vec<usize> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as usize)
        .collect()
}
fn xy(v: &J) -> Xy {
    let a = fv(v);
    [a[0], a[1]]
}
fn xys(v: &J) -> Vec<Xy> {
    v.as_array().unwrap().iter().map(xy).collect()
}

enum Grid {
    S(StructuredGrid),
    V(VertexGrid),
    U(UnstructuredGrid),
}

fn cells(inp: &J) -> Vec<Cell2d> {
    let centres = xys(&inp["centres"]);
    inp["cells"]
        .as_array()
        .unwrap()
        .iter()
        .zip(centres)
        .map(|(c, xc)| Cell2d {
            xc: xc[0],
            yc: xc[1],
            iverts: uv(c),
        })
        .collect()
}

/// Build the grid of a fixture; `angrot` replaces the stored rotation (for planted faults).
fn build(fx: &J, angrot: Option<f64>) -> Grid {
    let i = &fx["input"];
    let (xo, yo) = (i["xoff"].as_f64().unwrap(), i["yoff"].as_f64().unwrap());
    let a = angrot.unwrap_or(i["angrot"].as_f64().unwrap());
    let (top, botm) = (fv(&i["top"]), fv(&i["botm"]));
    match fx["kind"].as_str().unwrap() {
        "structured" => Grid::S(
            StructuredGrid::new(fv(&i["delr"]), fv(&i["delc"]), top, botm)
                .unwrap()
                .with_georef(xo, yo, a),
        ),
        "vertex" => Grid::V(
            VertexGrid::new(xys(&i["vertices"]), cells(i), top, botm)
                .unwrap()
                .with_georef(xo, yo, a),
        ),
        _ => {
            let ihc = uv(&i["ihc"]).iter().map(|h| *h as i64).collect();
            Grid::U(
                UnstructuredGrid::new(
                    xys(&i["vertices"]),
                    cells(i),
                    top,
                    botm,
                    Some(uv(&i["ncpl"])),
                )
                .unwrap()
                .with_connections(uv(&i["iac"]), uv(&i["ja"]), ihc)
                .unwrap()
                .with_georef(xo, yo, a),
            )
        }
    }
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    a == b || (a - b).abs() <= rel * a.abs().max(b.abs())
}

fn same(what: &str, got: &[f64], want: &[f64], rel: f64) -> Result<(), String> {
    if got.len() != want.len() {
        return Err(format!(
            "{what}: {} values, FloPy has {}",
            got.len(),
            want.len()
        ));
    }
    match got.iter().zip(want).position(|(g, w)| !close(*g, *w, rel)) {
        Some(k) => Err(format!("{what}[{k}]: {} vs FloPy {}", got[k], want[k])),
        None => Ok(()),
    }
}

/// Every grid property against FloPy. Coordinates must be bit-identical (`rel = 0`).
fn check_props(g: &Grid, p: &J) -> Result<(), String> {
    let nested = |v: &J| -> Vec<f64> { v.as_array().unwrap().iter().flat_map(fv).collect() };
    let (counts, ext, xc, yc, zc, xv, yv, area, thick, tb) = match g {
        Grid::S(s) => {
            let (xc, yc) = s.xycellcenters();
            let (xv, yv) = s.xyvertices();
            let n = [s.nlay(), s.ncpl(), s.nnodes()];
            let (z, a, t) = (s.zcellcenters(), s.area(), s.cell_thickness());
            (n, s.extent(), xc, yc, z, xv, yv, a, t, s.top_botm())
        }
        Grid::V(v) => {
            let (xc, yc) = v.xycellcenters();
            let (xv, yv) = v.xyvertices();
            let n = [v.nlay(), v.ncpl(), v.nnodes()];
            let (z, a, t) = (v.zcellcenters(), v.area(), v.cell_thickness());
            (
                n,
                v.extent(),
                xc,
                yc,
                z,
                xv.concat(),
                yv.concat(),
                a,
                t,
                v.top_botm(),
            )
        }
        Grid::U(u) => {
            let (xc, yc) = u.xycellcenters();
            let (xv, yv) = u.xyvertices();
            // FloPy's unstructured ncpl is a per-layer array; 0 stands for "it matched".
            let ncpl = if uv(&p["ncpl"]) == u.ncpl() {
                0
            } else {
                usize::MAX
            };
            let n = [u.nlay(), ncpl, u.nnodes()];
            let (z, a, t) = (u.zcellcenters(), u.area(), u.cell_thickness());
            (
                n,
                u.extent(),
                xc,
                yc,
                z,
                xv.concat(),
                yv.concat(),
                a,
                t,
                u.top_botm(),
            )
        }
    };
    let want_ncpl = p["ncpl"].as_u64().map_or(0, |n| n as usize);
    let want = [
        p["nlay"].as_u64().unwrap() as usize,
        want_ncpl,
        p["nnodes"].as_u64().unwrap() as usize,
    ];
    if counts != want {
        return Err(format!("counts {counts:?}, FloPy {want:?}"));
    }
    let xvw = if matches!(g, Grid::S(_)) {
        fv(&p["xvertices"])
    } else {
        nested(&p["xvertices"])
    };
    let yvw = if matches!(g, Grid::S(_)) {
        fv(&p["yvertices"])
    } else {
        nested(&p["yvertices"])
    };
    same("extent", &ext, &fv(&p["extent"]), 0.0)?;
    same("xcellcenters", &xc, &fv(&p["xcellcenters"]), 0.0)?;
    same("ycellcenters", &yc, &fv(&p["ycellcenters"]), 0.0)?;
    same("zcellcenters", &zc, &fv(&p["zcellcenters"]), 0.0)?;
    same("xvertices", &xv, &xvw, 0.0)?;
    same("yvertices", &yv, &yvw, 0.0)?;
    same("area", &area, &fv(&p["area"]), 0.0)?;
    same("cell_thickness", &thick, &fv(&p["cell_thickness"]), 0.0)?;
    same("top_botm", &tb, &fv(&p["top_botm"]), 0.0)
}

/// flors `intersect` answers in the same shape the fixture script stores FloPy's.
fn answer(g: &Grid, c: &J) -> Option<Vec<Option<usize>>> {
    let (x, y, local) = (
        c["x"].as_f64().unwrap(),
        c["y"].as_f64().unwrap(),
        c["local"] == true,
    );
    let z = c["z"].as_f64();
    match (g, z) {
        (Grid::S(s), None) => {
            let r = if local {
                s.intersect_local(x, y)
            } else {
                s.intersect(x, y)
            };
            r.map(|(i, j)| vec![Some(i), Some(j)])
        }
        (Grid::S(s), Some(z)) => s
            .intersect_z(x, y, z)
            .map(|h| vec![h.layer, Some(h.row), Some(h.col)]),
        (Grid::V(v), None) => {
            let r = if local {
                v.intersect_local(x, y)
            } else {
                v.intersect(x, y)
            };
            r.map(|c| vec![Some(c)])
        }
        (Grid::V(v), Some(z)) => v.intersect_z(x, y, z).map(|(l, c)| vec![Some(l), Some(c)]),
        (Grid::U(u), None) => {
            let r = if local {
                u.intersect_local(x, y)
            } else {
                u.intersect(x, y)
            };
            r.map(|c| vec![Some(c)])
        }
        (Grid::U(u), Some(z)) => u.intersect_z(x, y, z).map(|c| vec![Some(c)]),
    }
}

fn check_intersect(g: &Grid, cases: &J) -> Result<usize, String> {
    let mut bad = Vec::new();
    let cases = cases.as_array().unwrap();
    for c in cases {
        let want: Option<Vec<Option<usize>>> = serde_json::from_value(c["result"].clone()).unwrap();
        let got = answer(g, c);
        if got != want {
            bad.push(format!("{c}: flors {got:?}"));
        }
    }
    if bad.is_empty() {
        Ok(cases.len())
    } else {
        Err(format!(
            "{} of {}: {}",
            bad.len(),
            cases.len(),
            bad.join("\n")
        ))
    }
}

fn intersector(g: &Grid) -> GridIntersect {
    match g {
        Grid::S(s) => GridIntersect::structured(s),
        Grid::V(v) => GridIntersect::vertex(v),
        Grid::U(u) => GridIntersect::unstructured(u),
    }
}

/// Compare `(cellid, measure)` lists: ids exactly, measures to 1e-9 relative.
fn same_hits(name: &str, got: &[(usize, f64)], want: &J, key: &str) -> Result<(), String> {
    let want: Vec<(usize, f64)> = want
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["cellid"].as_u64().unwrap() as usize,
                r[key].as_f64().unwrap(),
            )
        })
        .collect();
    let ids = |v: &[(usize, f64)]| v.iter().map(|h| h.0).collect::<Vec<_>>();
    if ids(got) != ids(&want) {
        return Err(format!(
            "{name}: cells {:?}, FloPy {:?}",
            ids(got),
            ids(&want)
        ));
    }
    for (g, w) in got.iter().zip(&want) {
        if !close(g.1, w.1, 1e-9) {
            return Err(format!(
                "{name}: cell {} {key} {} vs FloPy {}",
                g.0, g.1, w.1
            ));
        }
    }
    Ok(())
}

fn polygon_parts(c: &J) -> Vec<PolygonShape> {
    let ring_list = |v: &J| v.as_array().unwrap().iter().map(xys).collect();
    c["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| PolygonShape {
            shell: xys(&p["shell"]),
            holes: ring_list(&p["holes"]),
        })
        .collect()
}

fn area_hits(gi: &GridIntersect, c: &J, frac: Option<f64>) -> Vec<(usize, f64)> {
    let hits = gi.polygons(&polygon_parts(c), frac);
    hits.iter().map(|h| (h.cellid, h.area)).collect()
}

fn check_points(gi: &GridIntersect, cases: &J) -> Result<usize, String> {
    for c in cases.as_array().unwrap() {
        let hits = gi.points(&xys(&c["points"]), c["return_all"] == true);
        let mut got: Vec<(usize, Vec<Xy>)> =
            hits.into_iter().map(|h| (h.cellid, h.points)).collect();
        let mut want: Vec<(usize, Vec<Xy>)> = c["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["cellid"].as_u64().unwrap() as usize, xys(&r["points"])))
            .collect();
        for (_, p) in got.iter_mut().chain(want.iter_mut()) {
            p.sort_by(|a, b| a.partial_cmp(b).unwrap());
        }
        if got != want {
            return Err(format!("{}: flors {got:?}, FloPy {want:?}", c["name"]));
        }
    }
    Ok(cases.as_array().unwrap().len())
}

fn check_points_to_cellids(gi: &GridIntersect, cases: &J) -> Result<usize, String> {
    let cases = cases.as_array().unwrap();
    let pts: Vec<[f64; 3]> = cases
        .iter()
        .map(|c| fv(&c["point"]).try_into().unwrap())
        .collect();
    for (c, got) in cases.iter().zip(gi.points_to_cellids_z(&pts)) {
        let want = (
            c["cellid"].as_u64().map(|v| v as usize),
            c["layer"].as_u64().map(|v| v as usize),
        );
        if got != want {
            return Err(format!("{c}: flors {got:?}"));
        }
    }
    Ok(cases.len())
}
