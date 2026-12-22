//! Public surface: the FloPy-style simulation, model and package API (finding, naming,
//! removing, data access, model grid, model time and outputs), checked against FloPy 3.12.0.
//!
//! Fixtures come from `scripts/fixtures_api.py`: FloPy's view of every official example
//! (examples.json) and of simulations FloPy built (built.json). Values are compared exactly;
//! arrays through a hash of their IEEE 754 bits.
#[path = "fixtures/api/data_checks.rs"]
mod data_checks;
#[path = "fixtures/api/manage_checks.rs"]
mod manage_checks;
#[path = "fixtures/api/model_checks.rs"]
mod model_checks;
#[path = "fixtures/api/output_checks.rs"]
mod output_checks;
#[path = "fixtures/api/support.rs"]
mod support;
#[path = "fixtures/api/write_checks.rs"]
mod write_checks;

use flors::load::parse_package;
use flors::sim::Model;
use flors::{load_simulation, ModelGrid, Simulation, Tok, Value};
use std::path::Path;
use support::*;

/// Every model of every example: package names, grid and time equal FloPy's.
#[test]
fn every_example_model_matches_flopy() {
    let Some(ex) = examples() else {
        eprintln!("no examples folder; skipping");
        return;
    };
    let fx = fixture("examples");
    let (mut models, mut grids, mut times) = (0, 0, 0);
    let mut bad = Vec::new();
    for (dir, sfx) in fx.as_object().unwrap() {
        let sim = load_simulation(ex.join(dir)).unwrap_or_else(|e| panic!("{dir}: {e}"));
        for mfx in sfx["models"].as_array().unwrap() {
            let name = mfx["name"].as_str().unwrap();
            let m = sim.get_model(name).unwrap();
            models += 1;
            let mut fail = |what: &str, r: Result<(), String>| {
                if let Err(e) = r {
                    bad.push(format!("{dir} {name} {what}: {e}"));
                }
            };
            fail("names", model_checks::names(m, mfx));
            if mfx["grid"].get("error").is_none() {
                grids += 1;
                let g = m.modelgrid().map_err(|e| e.to_string());
                fail("grid", g.and_then(|g| model_checks::grid(&g, &mfx["grid"])));
            }
            if mfx["time"].get("error").is_none() {
                times += 1;
                let t = sim.modeltime(name).ok_or("no model time".to_string());
                fail("time", t.and_then(|t| model_checks::time(&t, &mfx["time"])));
            }
        }
    }
    eprintln!(
        "{} simulations, {models} models: names, {grids} grids and {times} model times \
         checked against FloPy; {} differ",
        fx.as_object().unwrap().len(),
        bad.len()
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Planted faults: a renamed CHD, a moved origin, one changed cell top and one changed
/// period length must each fail the checks above, or their passing proves nothing.
#[test]
fn changed_names_grid_or_time_fail_the_checks() {
    let Some(ex) = examples() else {
        return;
    };
    let fx = fixture("examples");
    let mfx = &fx["ex-gwf-twri01"]["models"][0];
    let mut sim = load_simulation(ex.join("ex-gwf-twri01")).unwrap();
    assert_eq!(model_checks::names(&sim.models[0], mfx), Ok(()));
    let mut renamed = sim.models[0].clone();
    renamed.get_package_mut("chd").unwrap().pname = Some("other".into());
    assert!(model_checks::names(&renamed, mfx).is_err());
    let ok = sim.models[0].modelgrid().unwrap();
    assert_eq!(model_checks::grid(&ok, &mfx["grid"]), Ok(()));
    let dis = sim.models[0].get_package_mut("dis").unwrap();
    dis.set("xorigin", 0.5).unwrap();
    let moved = sim.models[0].modelgrid().unwrap();
    assert!(model_checks::grid(&moved, &mfx["grid"]).is_err());
    let dis = sim.models[0].get_package_mut("dis").unwrap();
    dis.set("xorigin", 0.0).unwrap();
    let mut top = dis.get_array("top", 225).unwrap();
    top[100] += 1e-9;
    dis.set("top", flors::Array::Values(top)).unwrap();
    let g = sim.models[0].modelgrid().unwrap();
    assert!(model_checks::grid(&g, &mfx["grid"])
        .unwrap_err()
        .starts_with("top"));
    let name = sim.models[0].name.clone();
    assert_eq!(
        model_checks::time(&sim.modeltime(&name).unwrap(), &mfx["time"]),
        Ok(())
    );
    sim.tdis
        .set(
            "perioddata",
            Value::Rows(vec![vec![Tok::Num(86400.5), Tok::Int(1), Tok::Num(1.0)]]),
        )
        .unwrap();
    let t = sim.modeltime(&name).unwrap();
    assert!(model_checks::time(&t, &mfx["time"]).is_err());
}

/// Rotated and offset DIS, DISV and DISU grids FloPy wrote and read back.
#[test]
fn rotated_grids_match_flopy() {
    let fx = fixture("built");
    for (name, case) in fx["grids"].as_object().unwrap() {
        let comp = case["component"].as_str().unwrap();
        let ncell = match comp {
            "gwf-dis" => 3,
            "gwf-disv" => 2,
            _ => 1,
        };
        let text = case["text"].as_str().unwrap();
        let p = parse_package(comp, name, text, Path::new("."), Some(ncell)).unwrap();
        let g = ModelGrid::from_package(&p).unwrap();
        model_checks::grid(&g, &case["grid"]).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

fn names_of(m: &Model) -> Vec<[String; 2]> {
    m.packages
        .iter()
        .zip(m.package_names())
        .map(|(p, n)| [n, p.fname.clone()])
        .collect()
}

fn json_pairs(j: &serde_json::Value) -> Vec<[String; 2]> {
    let rows = j.as_array().unwrap();
    let s = |r: &serde_json::Value, i: usize| r[i].as_str().unwrap().to_string();
    rows.iter().map(|r| [s(r, 0), s(r, 1)]).collect()
}

/// `add_flopy` gives the package and file names FloPy gives, and the name file carries
/// them; a second IMS gets FloPy's file name.
#[test]
fn flopy_style_names_match_flopy() {
    let fx = &fixture("built")["naming"];
    let mut sim = Simulation::new("s", "unused").unwrap();
    sim.add_solution("ims", &["m"]).unwrap();
    let m = sim.add_model("gwf", "m").unwrap();
    for t in ["dis", "chd", "chd", "chd", "wel", "wel", "rcha"] {
        m.add_flopy(t).unwrap();
    }
    m.packages[5].pname = Some("mywel".into());
    assert_eq!(names_of(m), json_pairs(&fx["packages"]));
    let nam = parse_package(
        "gwf-nam",
        "m.nam",
        fx["nam"].as_str().unwrap(),
        Path::new("."),
        None,
    )
    .unwrap();
    let ours = sim.models[0].name_file().unwrap();
    assert_eq!(ours.get_rows("packages"), nam.get_rows("packages"));
    let second = sim.add_solution("ims", &["m2"]).unwrap();
    assert_eq!(second.fname, fx["second_ims"].as_str().unwrap());
}

#[test]
fn remove_model_matches_flopy() {
    manage_checks::remove_model();
}

#[test]
fn rename_all_packages_matches_flopy() {
    manage_checks::rename();
}

/// get_package by name, type, file name and name prefix gives FloPy's answers.
#[test]
fn package_lookups_match_flopy() {
    if let Some(ex) = examples() {
        manage_checks::lookups(&ex);
    }
}

/// Needs FLORS_MF6.
#[test]
fn added_exchange_and_solution_group_run_like_the_original() {
    if let (Some(ex), Some(mf6)) = (examples(), mf6()) {
        manage_checks::exchange_and_groups(&ex, &mf6);
    }
}

/// Needs FLORS_MF6.
#[test]
fn set_sim_path_carries_data_files() {
    if let Some(mf6) = mf6() {
        manage_checks::sim_path_copies_files(&mf6);
    }
}

/// FloPy's `get_data()` period dictionaries of six examples (structured, vertex and
/// unstructured cell ids, time-series names, boundnames, keystring rows) equal flors'.
#[test]
fn period_dictionaries_match_flopy() {
    if let Some(ex) = examples() {
        let bad = data_checks::period_dicts(&ex, &fixture("examples"));
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}

/// Planted faults: a changed rate, a dropped row and a moved cell must each fail.
#[test]
fn changed_period_rows_fail_the_check() {
    let Some(ex) = examples() else {
        return;
    };
    let fx = fixture("examples");
    let want = &fx["ex-gwf-twri01"]["models"][0]["periods"];
    let wel = want
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e[0] == "ex-gwf-twri01.wel");
    let want = &wel.unwrap()[2];
    let sim = load_simulation(ex.join("ex-gwf-twri01")).unwrap();
    let p = sim.models[0].get_package("wel").unwrap();
    assert_eq!(
        data_checks::same_dict(p, "stress_period_data", want, false),
        Ok(())
    );
    let rows = p.get_period_dict("stress_period_data");
    let plants: [fn(&mut Vec<Vec<Tok>>); 3] = [
        |r| r[0][1] = Tok::Num(-5.000001),
        |r| {
            r.pop();
        },
        |r| r[2][0] = Tok::Cell(vec![0, 0, 0]),
    ];
    for plant in plants {
        let mut q = p.clone();
        let mut d = rows.clone();
        plant(d.get_mut(&0).unwrap());
        q.set_period_dict("stress_period_data", d).unwrap();
        assert!(data_checks::same_dict(&q, "stress_period_data", want, false).is_err());
    }
}

/// OC records given as FloPy takes them (values only) equal FloPy's written OC file.
#[test]
fn records_from_values_match_flopy_oc() {
    data_checks::oc_records(fixture("built")["oc"].as_str().unwrap());
}

/// Array layers read and replaced as FloPy's `get_data(layer=)` and `set_data(layer=)`.
#[test]
fn array_layers_get_and_set() {
    if let Some(ex) = examples() {
        data_checks::layers(&ex);
    }
}

/// OBS continuous blocks and TAS blocks at non-integer times write what FloPy writes.
#[test]
fn obs_continuous_and_tas_times_match_flopy() {
    write_checks::obs_tas(&fixture("built")["obs_tas"]);
    write_checks::loaded_whole_number_times();
}

/// Planted: a misplaced observation cell and a changed TAS time must change the words.
#[test]
fn changed_obs_or_tas_fails_the_check() {
    let fx = &fixture("built")["obs_tas"];
    let mut obs = flors::Package::new("utl-obs", "m.obs").unwrap();
    obs.set("digits", 10i64).unwrap();
    let r = vec![
        Tok::from("d1"),
        Tok::from("DRAWDOWN"),
        Tok::Cell(vec![0, 0, 1]),
    ];
    obs.add_continuous("drawdown.csv", false, vec![r]).unwrap();
    let want = write_checks::words(fx["obs"].as_str().unwrap());
    assert_ne!(write_checks::words(&obs.render()), want);
    let tas = fx["tas"]
        .as_str()
        .unwrap()
        .replace("0.50000000", "0.50000001");
    assert_ne!(
        write_checks::words(&tas),
        write_checks::words(fx["tas"].as_str().unwrap())
    );
}

/// A DIS without NROW is refused before anything is written.
#[test]
fn missing_required_variable_is_refused() {
    write_checks::missing_nrow_refused(&scratch("required").join("sim"));
}

/// No package of any example lacks a required variable, so the check refuses nothing
/// MODFLOW 6 runs.
#[test]
fn no_example_package_lacks_a_required_variable() {
    let Some(ex) = examples() else {
        return;
    };
    let mut bad = Vec::new();
    let mut n = 0;
    for dir in fixture("examples").as_object().unwrap().keys() {
        let sim = load_simulation(ex.join(dir)).unwrap();
        for p in sim.packages() {
            n += 1;
            if !p.missing_required().is_empty() {
                bad.push(format!("{dir} {}: {:?}", p.fname, p.missing_required()));
            }
        }
    }
    eprintln!("{n} packages of the examples checked for required variables");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// fill_defaults gives each component the values FloPy writes when it is built bare.
#[test]
fn filled_defaults_match_flopy() {
    let bad = write_checks::defaults(&fixture("built")["defaults"]);
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}

/// Output file names of all 234 example models equal FloPy's `model.output`.
#[test]
fn model_outputs_match_flopy_on_every_example() {
    let Some(ex) = examples() else {
        return;
    };
    let (mut n, mut bad) = (0, Vec::new());
    for (dir, sfx) in fixture("examples").as_object().unwrap() {
        let sim = load_simulation(ex.join(dir)).unwrap();
        for mfx in sfx["models"].as_array().unwrap() {
            let o = sim.model_output(mfx["name"].as_str().unwrap()).unwrap();
            n += 1;
            if let Err(e) = output_checks::same_names(&o, &mfx["output"]) {
                bad.push(format!("{dir} {}: {e}", mfx["name"]));
            }
        }
    }
    eprintln!("{n} model outputs checked against FloPy");
    assert!(n >= 234 && bad.is_empty(), "{}", bad.join("\n"));
}

/// Planted: a renamed head file and a lost OC must fail the name check.
#[test]
fn changed_output_names_fail_the_check() {
    let Some(ex) = examples() else {
        return;
    };
    let fx = fixture("examples");
    let want = &fx["ex-gwf-twri01"]["models"][0]["output"];
    let sim = load_simulation(ex.join("ex-gwf-twri01")).unwrap();
    let mut o = sim.model_output("ex-gwf-twri01").unwrap();
    assert_eq!(output_checks::same_names(&o, want), Ok(()));
    o.layer_files[0].1 = Some("other.hds".into());
    assert!(output_checks::same_names(&o, want).is_err());
    o.oc = false;
    assert!(output_checks::same_names(&o, want).is_err());
}

/// Needs FLORS_MF6. After a run, every output file named for a GWF model with
/// observations and for a GWF plus GWT simulation exists and opens with its reader.
#[test]
fn model_output_files_open_after_a_run() {
    let (Some(ex), Some(mf6)) = (examples(), mf6()) else {
        return;
    };
    for dir in ["ex-gwf-advtidal", "ex-gwt-mt3dms-p01a"] {
        let mut sim = load_simulation(ex.join(dir)).unwrap();
        sim.set_sim_path(scratch(&format!("output_{dir}")));
        sim.write().unwrap();
        assert!(run(&mf6, sim.sim_path()), "{dir} did not run");
        for name in sim.model_names() {
            let o = sim.model_output(&name).unwrap();
            let n = output_checks::opened(&o);
            eprintln!("{dir} {name}: {n} output files opened");
        }
    }
    let sim = load_simulation(ex.join("ex-gwf-advtidal")).unwrap();
    let o = sim.model_output("ex-gwf-advtidal").unwrap();
    // The GHB's OBS child and the model's OBS package with two continuous blocks.
    let want = [
        "ex-gwf-advtidal.ghb.obs.csv",
        "ex-gwf-advtidal.obs.flow.csv",
        "ex-gwf-advtidal.obs.head.csv",
    ];
    let mut got = o.obs.clone();
    got.sort();
    assert_eq!(got, want);
}
