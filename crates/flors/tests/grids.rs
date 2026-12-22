//! Public surface: model grids and grid intersection, checked against the answers FloPy
//! 3.12.0 gives for the same input (fixtures made by scripts/fixtures_grids.py).
//! Cell ids must match exactly; lengths and areas to 1e-9 relative.
include!("fixtures/grids/support.rs");

use flors::grid::pairwise_sum;

/// Cases matched cell by cell, and the ill-conditioned cases that were not.
#[derive(Debug, Default, Clone, PartialEq)]
struct Tally {
    exact: usize,
    loose: Vec<String>,
}

/// Cell by cell first. A case the fixture script marks ill-conditioned (a grid corner
/// within 1e-9 of a shape edge but not on it) has no answer beyond rounding: whether a
/// stretch lies left or right of a nearly collinear edge, or on it, follows from 1e-13
/// perturbations, and GEOS may fall back to snapping. FloPy then even counts some
/// stretches twice, and both drop stretches that run along the outer boundary. Such a
/// case only has to give every FloPy cell holding more than 1e-9 of FloPy's total and,
/// without `return_all`, no more in total than FloPy or shapely's shape-in-grid measure.
fn compare(c: &J, got: &[(usize, f64)], want: &J, key: &str, t: &mut Tally) -> Result<(), String> {
    let name = c["name"].to_string();
    let Err(e) = same_hits(&name, got, want, key) else {
        t.exact += 1;
        return Ok(());
    };
    if c["ill_conditioned"] != true {
        return Err(e);
    }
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
    let sum = |v: &[(usize, f64)]| v.iter().map(|h| h.1).sum::<f64>();
    let (g, w) = (sum(got), sum(&want));
    let most = w.max(c["inside_total"].as_f64().unwrap());
    let all_found = want
        .iter()
        .filter(|h| h.1 > 1e-9 * w)
        .all(|h| got.iter().any(|x| x.0 == h.0));
    let total_ok = c["return_all"] == true || g <= most * (1.0 + 1e-9);
    if all_found && total_ok {
        let opt = c.get("return_all").or(c.get("min_area_fraction")).unwrap();
        t.loose
            .push(format!("{} {opt}", c["name"].as_str().unwrap()));
        return Ok(());
    }
    Err(format!(
        "{e} (ill-conditioned; flors total {g}, at most {most})"
    ))
}

fn check_lines(gi: &GridIntersect, cases: &J, t: &mut Tally) -> Result<(), String> {
    for c in cases.as_array().unwrap() {
        let parts: Vec<Vec<Xy>> = c["parts"].as_array().unwrap().iter().map(xys).collect();
        let hits = gi.lines(&parts, c["return_all"] == true);
        let got: Vec<(usize, f64)> = hits.iter().map(|h| (h.cellid, h.length)).collect();
        compare(c, &got, &c["result"], "length", t)?;
        if c["return_all"] == false {
            inside_total_matches(c, &got)?;
        }
    }
    Ok(())
}

/// Independent of FloPy: what flors hands out adds up to shapely's measure of the shape
/// inside the whole grid. Skipped for ill-conditioned cases, where that union is no surer.
fn inside_total_matches(c: &J, got: &[(usize, f64)]) -> Result<(), String> {
    if c["ill_conditioned"] == true {
        return Ok(());
    }
    let total: f64 = got.iter().map(|h| h.1).sum();
    let inside = c["inside_total"].as_f64().unwrap();
    if close(total, inside, 1e-9) || (total.abs() < 1e-12 && inside.abs() < 1e-12) {
        Ok(())
    } else {
        Err(format!(
            "{}: flors total {total}, shapely inside the grid {inside}",
            c["name"]
        ))
    }
}

/// flors against each cell's own shapely answer, which equals FloPy's except where FloPy
/// merges GeometryCollection results (see `explain_flopy_polygons`).
fn check_polygons(gi: &GridIntersect, cases: &J, t: &mut Tally) -> Result<(), String> {
    for c in cases.as_array().unwrap() {
        let frac = c["min_area_fraction"].as_f64();
        let got = area_hits(gi, c, frac);
        compare(c, &got, &c["shapely_result"], "area", t)?;
        if frac.is_none() {
            inside_total_matches(c, &got)?;
        }
    }
    Ok(())
}

/// FloPy 3.12.0 rebuilds every GeometryCollection result in one `np.apply_along_axis` call,
/// so each such cell gets the summed area of all of them. Check that this alone explains
/// every difference between FloPy and flors; returns how many cells it affected.
fn explain_flopy_polygons(gi: &GridIntersect, cases: &J) -> Result<usize, String> {
    let mut merged = 0;
    for c in cases.as_array().unwrap() {
        if c["ill_conditioned"] == true {
            continue;
        }
        let all = area_hits(gi, c, None);
        let gc = uv(&c["gc_cells"]);
        let own = |id: usize| all.iter().find(|h| h.0 == id).map_or(0.0, |h| h.1);
        let gc_sum: f64 = gc.iter().map(|id| own(*id)).sum();
        let flors_ids: Vec<usize> = area_hits(gi, c, c["min_area_fraction"].as_f64())
            .iter()
            .map(|h| h.0)
            .filter(|id| !gc.contains(id))
            .collect();
        let mut flopy_ids = Vec::new();
        for r in c["result"].as_array().unwrap() {
            let (id, a) = (
                r["cellid"].as_u64().unwrap() as usize,
                r["area"].as_f64().unwrap(),
            );
            let want = if gc.contains(&id) { gc_sum } else { own(id) };
            if !close(a, want, 1e-9) {
                return Err(format!(
                    "{}: cell {id} FloPy {a}, expected {want}",
                    c["name"]
                ));
            }
            if gc.contains(&id) {
                merged += 1;
            } else {
                flopy_ids.push(id);
            }
        }
        if flopy_ids != flors_ids {
            return Err(format!(
                "{}: FloPy {flopy_ids:?}, flors {flors_ids:?}",
                c["name"]
            ));
        }
    }
    Ok(merged)
}

#[test]
fn fixtures_come_from_flopy_3_12_0() {
    for name in FIXTURES {
        assert_eq!(load(name)["flopy"], "3.12.0", "{name}");
    }
}

#[test]
fn grid_properties_match_flopy_bit_for_bit() {
    for name in FIXTURES {
        let fx = load(name);
        check_props(&build(&fx, None), &fx["props"]).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn intersect_matches_flopy_with_offsets_rotation_and_z() {
    let mut total = 0;
    for name in FIXTURES {
        let fx = load(name);
        total += check_intersect(&build(&fx, None), &fx["intersect"])
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    assert!(total > 500, "only {total} intersect cases checked");
}

#[test]
fn gridintersect_matches_flopy_for_points_lines_and_polygons() {
    let (mut merged, mut lines, mut polys, mut errors) =
        (0, Tally::default(), Tally::default(), Vec::new());
    for name in FIXTURES {
        let fx = load(name);
        let Some(gx) = fx.get("gridintersect") else {
            continue;
        };
        let gi = intersector(&build(&fx, None));
        let (l0, p0) = (lines.loose.len(), polys.loose.len());
        let mut note =
            |r: Result<(), String>| errors.extend(r.err().map(|e| format!("{name}: {e}")));
        note(check_points(&gi, &gx["points"]).map(|_| ()));
        note(check_lines(&gi, &gx["lines"], &mut lines));
        note(check_polygons(&gi, &gx["polygons"], &mut polys));
        note(check_points_to_cellids(&gi, &gx["points_to_cellids"]).map(|_| ()));
        note(explain_flopy_polygons(&gi, &gx["polygons"]).map(|m| merged += m));
        for e in lines.loose[l0..]
            .iter_mut()
            .chain(polys.loose[p0..].iter_mut())
        {
            *e = format!("{name} {e}");
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    // Only s_plain "holed" has a hole edge on a grid line: cells 11 and 12, twice.
    assert_eq!(merged, 4, "FloPy merged-collection cells");
    // Pinned, so any change in which cases match FloPy cell by cell is seen.
    assert_eq!((lines.exact, polys.exact), (92, 82));
    let loose_lines = [
        "s_wide along_edge false",
        "s_wide along_edge true",
        "s_wide polyline false",
        "s_wide polyline true",
    ];
    assert_eq!(lines.loose, loose_lines);
    assert_eq!(
        polys.loose,
        ["v_rot cell_union null", "u_rot cell_union null"]
    );
}

#[test]
fn pairwise_sum_rounds_like_numpy() {
    // NumPy gives exactly 1.0 here; a running sum gives 0.9999999999999999.
    assert_eq!(pairwise_sum(&[0.1; 10]), 1.0);
    assert_ne!([0.1f64; 10].iter().fold(0.0, |s, v| s + v), 1.0);
}

#[test]
fn plant_wrong_rotation_sign_is_caught() {
    let fx = load("s_rot");
    let wrong = build(&fx, Some(-30.0));
    assert!(check_props(&wrong, &fx["props"]).is_err());
    assert!(check_intersect(&wrong, &fx["intersect"]).is_err());
}

#[test]
fn plant_tampered_flopy_answers_are_caught() {
    let mut fx = load("v_rot");
    let gi = intersector(&build(&fx, None));
    let gx = &mut fx["gridintersect"];
    fn first_hit(v: &mut J) -> &mut J {
        let mut cases = v.as_array_mut().unwrap().iter_mut();
        cases
            .find(|c| !c["result"].as_array().unwrap().is_empty())
            .unwrap()
    }
    let len = &mut first_hit(&mut gx["lines"])["result"][0]["length"];
    *len = J::from(len.as_f64().unwrap() * (1.0 + 1e-6));
    let t = &mut Tally::default();
    assert!(
        check_lines(&gi, &gx["lines"], t).is_err(),
        "a length off by 1e-6 passed"
    );
    let id = &mut first_hit(&mut gx["polygons"])["shapely_result"][0]["cellid"];
    *id = J::from(id.as_u64().unwrap() + 1);
    assert!(
        check_polygons(&gi, &gx["polygons"], t).is_err(),
        "a wrong cell id passed"
    );
    let pid = &mut first_hit(&mut gx["points"])["result"][0]["cellid"];
    *pid = J::from(pid.as_u64().unwrap() + 1);
    assert!(
        check_points(&gi, &gx["points"]).is_err(),
        "a wrong point cell passed"
    );
}

#[test]
fn plant_loose_match_still_needs_every_cell_and_the_total() {
    let fx = load("s_wide");
    let gi = intersector(&build(&fx, None));
    let lines = fx["gridintersect"]["lines"].as_array().unwrap();
    let c = lines
        .iter()
        .find(|c| c["name"] == "along_edge" && c["return_all"] == false)
        .unwrap();
    let parts: Vec<Vec<Xy>> = c["parts"].as_array().unwrap().iter().map(xys).collect();
    let got: Vec<(usize, f64)> = gi
        .lines(&parts, false)
        .iter()
        .map(|h| (h.cellid, h.length))
        .collect();
    let t = &mut Tally::default();
    assert!(compare(c, &got, &c["result"], "length", t).is_ok());
    assert!(
        compare(c, &got[1..], &c["result"], "length", t).is_err(),
        "a lost cell passed"
    );
    let mut long = got.clone();
    long[0].1 += c["inside_total"].as_f64().unwrap() * 1e-6;
    assert!(
        compare(c, &long, &c["result"], "length", t).is_err(),
        "too much length passed"
    );
}

#[test]
fn plant_upper_cell_on_shared_edge_is_caught() {
    // FloPy gives a line along a shared edge to the lower cell id; handing it to both is wrong.
    let fx = load("s_plain");
    let gi = intersector(&build(&fx, None));
    let lines = fx["gridintersect"]["lines"].as_array().unwrap();
    let edge = lines
        .iter()
        .find(|c| c["name"] == "along_edge" && c["return_all"] == false)
        .unwrap();
    let parts: Vec<Vec<Xy>> = edge["parts"].as_array().unwrap().iter().map(xys).collect();
    let both: Vec<(usize, f64)> = gi
        .lines(&parts, true)
        .iter()
        .map(|h| (h.cellid, h.length))
        .collect();
    assert!(same_hits("along_edge", &both, &edge["result"], "length").is_err());
}

#[test]
fn bad_shapes_are_rejected() {
    assert!(StructuredGrid::new(vec![1.0; 3], vec![1.0; 2], vec![0.0; 5], vec![-1.0; 6]).is_err());
    assert!(StructuredGrid::new(vec![1.0; 3], vec![1.0; 2], vec![0.0; 6], vec![-1.0; 7]).is_err());
    let tri = || {
        vec![Cell2d {
            xc: 0.3,
            yc: 0.3,
            iverts: vec![0, 1, 3],
        }]
    };
    let verts = vec![[0.0, 0.0], [0.0, 1.0], [1.0, 0.0]];
    assert!(VertexGrid::new(verts.clone(), tri(), vec![0.0], vec![-1.0]).is_err());
    let ok = vec![Cell2d {
        xc: 0.3,
        yc: 0.3,
        iverts: vec![0, 1, 2],
    }];
    assert!(
        UnstructuredGrid::new(verts, ok, vec![0.0; 2], vec![-1.0; 2], Some(vec![1, 2])).is_err()
    );
}
