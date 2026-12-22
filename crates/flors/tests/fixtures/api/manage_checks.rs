//! Package, model, solution and exchange management against FloPy and against MODFLOW 6.
use super::support::*;
use flors::load::parse_package;
use flors::value::{ExtArray, ExtFile};
use flors::{load_simulation, Array, Package, Simulation, Tok, Value};
use std::path::Path;

fn tiny_gwf(sim: &mut Simulation, name: &str) {
    let m = sim.add_model("gwf", name).unwrap();
    let dis = m.add("dis").unwrap();
    for (k, v) in [("nlay", 1i64), ("nrow", 1), ("ncol", 1)] {
        dis.set(k, v).unwrap();
    }
}

fn nam(text: &str) -> Package {
    parse_package("sim-nam", "mfsim.nam", text, Path::new("."), None).unwrap()
}

/// FloPy's remove_model drops the model, its exchanges and its solution entries.
pub fn remove_model() {
    let fx = &fixture("built")["remove_model"];
    let mut sim = Simulation::new("s", "unused").unwrap();
    for m in ["a", "b", "c"] {
        tiny_gwf(&mut sim, m);
    }
    sim.add_solution("ims", &["a", "b", "c"]).unwrap();
    for (b, f) in [("b", "ab.gwfgwf"), ("c", "ac.gwfgwf")] {
        sim.add_exchange("GWF6-GWF6", "a", b).unwrap().package.fname = f.into();
    }
    assert_eq!(sim.remove_model("B").map(|m| m.name), Some("b".into()));
    assert!(sim.remove_model("b").is_none(), "removed twice");
    let want = nam(fx["mfsim"].as_str().unwrap());
    let got = sim.sim_name_file().unwrap();
    for key in ["models", "exchanges"] {
        assert_eq!(got.get_rows(key), want.get_rows(key), "{key}");
    }
    // FloPy writes `ims6`, flors `IMS6`; MODFLOW 6 reads file types in any case.
    let lower = |r: Option<Vec<Vec<Tok>>>| {
        let lc = |t: &Tok| Tok::Str(flors::value::tok(t).to_ascii_lowercase());
        r.map(|rs| {
            rs.iter()
                .map(|r| r.iter().map(lc).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(
        lower(got.get_rows_in(1, "solutiongroup")),
        lower(want.get_rows_in(1, "solutiongroup"))
    );
    let names: Vec<String> = fx["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().into())
        .collect();
    assert_eq!(sim.model_names(), names);
}

/// rename_all_packages gives FloPy's file names.
pub fn rename() {
    let fx = &fixture("built")["rename"];
    let mut m = flors::sim::Model::new("gwf", "m").unwrap();
    for t in ["dis", "chd", "chd", "chd", "npf"] {
        m.add(t).unwrap();
    }
    m.rename_all_packages("new");
    let files: Vec<&str> = m.packages.iter().map(|p| p.fname.as_str()).collect();
    let want: Vec<&str> = fx["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect();
    assert_eq!(files, want);
    assert_eq!(m.options.fname, fx["nam"].as_str().unwrap());
}

/// Lookups and removal on a loaded example, against FloPy's answers.
pub fn lookups(ex: &Path) {
    let fx = &fixture("built")["lookups"];
    let sim = load_simulation(ex.join("ex-gwf-advtidal")).unwrap();
    let m = &sim.models[0];
    for (key, want) in fx["get"].as_object().unwrap() {
        let got: Vec<&str> = m
            .get_packages(key)
            .iter()
            .map(|p| p.fname.as_str())
            .collect();
        let want: Vec<&str> = match want {
            serde_json::Value::Null => vec![],
            w => w
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap())
                .collect(),
        };
        assert_eq!(got, want, "get_packages({key:?})");
        assert_eq!(
            m.get_package(key).map(|p| p.fname.as_str()),
            want.first().copied()
        );
    }
    let mut m = m.clone();
    let gone = m.remove_package("rch");
    assert_eq!(gone.len(), 3, "every RCH package of the type goes");
    assert!(m.get_package("rch").is_none());
    let left = m.package_names();
    assert!(!left.iter().any(|n| n.starts_with("rch")), "{left:?}");
    assert!(m.update_package_filename("evt", "renamed.evt"));
    assert_eq!(m.get_package("renamed.evt").unwrap().package_type(), "evt");
    assert!(!m.update_package_filename("nothing", "x"));
}

/// An exchange registered with add_exchange and a second solution group run in MODFLOW 6
/// with outputs identical to the original example.
pub fn exchange_and_groups(ex: &Path, mf6: &str) {
    let work = scratch("exchange_groups");
    let case = |name: &str, change: &dyn Fn(&mut Simulation), outputs: &[&str]| {
        let (a, b) = (work.join(name).join("A"), work.join(name).join("B"));
        copy_dir(&ex.join(name), &a);
        assert!(run(mf6, &a), "original {name}");
        let mut sim = load_simulation(ex.join(name)).unwrap();
        change(&mut sim);
        sim.set_sim_path(&b);
        sim.write().unwrap();
        assert!(run(mf6, &b), "changed {name}");
        for f in outputs {
            assert!(same_file(&a, &b, f), "{name}: {f} differs");
        }
    };
    case(
        "ex-gwf-u1gwfgwf-s1",
        &|sim| {
            let old = sim.remove_exchange("GWF6-GWF6").remove(0);
            let e = sim.add_exchange("gwf6-gwf6", "outer", "inner").unwrap();
            assert_eq!(e.package.fname, "ex-gwf-u1gwfgwf-s1.gwfgwf");
            e.package = old.package;
        },
        &["outer.hds", "inner.hds"],
    );
    case(
        "ex-gwt-mt3dms-p01a",
        &|sim| {
            let (gwt, models) = sim.remove_solution("gwt-p01-mf6.ims").unwrap();
            let g = sim.add_solution_group(None);
            assert_eq!(g, 1);
            let refs: Vec<&str> = models.iter().map(String::as_str).collect();
            *sim.add_solution_in(g, "ims", &refs).unwrap() = gwt;
            let text = sim.sim_name_file().unwrap().render();
            assert!(text.contains("BEGIN solutiongroup  2"), "{text}");
        },
        &["gwf-p01-mf6.hds", "gwt-p01-mf6.ucn"],
    );
    let _ = std::fs::remove_dir_all(&work);
}

/// set_sim_path carries a data file the user put next to the model into the new folder;
/// moving by hand (changing `ws`) leaves it behind and MODFLOW 6 stops.
pub fn sim_path_copies_files(mf6: &str) {
    let work = scratch("sim_path");
    let build = |ws: &Path| {
        let mut sim = Simulation::new("p", ws).unwrap();
        sim.tdis.set("nper", 1i64).unwrap();
        let pd = vec![vec![Tok::Num(1.0), Tok::Int(1), Tok::Num(1.0)]];
        sim.tdis.set("perioddata", Value::Rows(pd)).unwrap();
        sim.add_solution("ims", &["m"]).unwrap();
        tiny_gwf(&mut sim, "m");
        let m = sim.get_model_mut("m").unwrap();
        let dis = m.get_package_mut("dis").unwrap();
        for (k, v) in [("delr", 1.0), ("delc", 1.0), ("top", 1.0), ("botm", 0.0)] {
            dis.set(k, Array::Const(v)).unwrap();
        }
        let k = ExtArray {
            file: ExtFile {
                fname: "k.txt".into(),
                source: None,
            },
            factor: None,
            binary: false,
            iprn: None,
            data: Array::Values(vec![2.5]),
        };
        let npf = m.add("npf").unwrap();
        npf.set("icelltype", Array::ConstInt(0)).unwrap();
        npf.set("k", Array::External(Box::new(k))).unwrap();
        m.add("ic").unwrap().set("strt", Array::Const(1.0)).unwrap();
        sim
    };
    let first = work.join("first");
    let mut sim = build(&first);
    sim.write().unwrap();
    std::fs::write(first.join("k.txt"), "2.5\n").unwrap();
    assert!(run(mf6, &first));
    sim.set_sim_path(work.join("moved"));
    sim.write().unwrap();
    assert!(run(mf6, &work.join("moved")), "moved copy runs");
    let mut by_hand = build(&first);
    by_hand.ws = work.join("by_hand");
    by_hand.write().unwrap();
    assert!(!work.join("by_hand/k.txt").exists());
    assert!(
        !run(mf6, &work.join("by_hand")),
        "planted: missing data file"
    );
    let _ = std::fs::remove_dir_all(&work);
}
