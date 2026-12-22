//! Output accessor checks: file names against FloPy's `model.output`, files opened after
//! a MODFLOW 6 run.
use flors::sim::ModelOutput;
use serde_json::Value as J;

fn names(j: &J) -> Option<Vec<String>> {
    j.as_array()
        .map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect())
}

/// One model's output names against FloPy's: methods, listing, budget and OC files.
pub fn same_names(o: &ModelOutput, fx: &J) -> Result<(), String> {
    let mut methods = o.methods();
    let flopy = names(&fx["methods"]).unwrap();
    // FloPy 3.12.0 gives GWE and PRT models with OC no list(); flors keeps it.
    if matches!(o.mtype.as_str(), "gwe" | "prt") && o.oc && !flopy.contains(&"list()".into()) {
        methods.retain(|m| m != "list()");
    } else if names(&fx["lst"]) != Some(vec![o.list.clone()]) {
        return Err(format!("list file {}, FloPy {}", o.list, fx["lst"]));
    }
    if methods != flopy {
        return Err(format!("methods {methods:?}, FloPy {flopy:?}"));
    }
    if o.oc {
        let one = |f: &Option<String>| f.clone().map(|f| vec![f]);
        if one(&o.budget) != names(&fx["budget"]) || one(&o.budgetcsv) != names(&fx["budgetcsv"]) {
            return Err(format!(
                "budget {:?} {:?}, FloPy {} {}",
                o.budget, o.budgetcsv, fx["budget"], fx["budgetcsv"]
            ));
        }
    }
    for (kind, file) in &o.layer_files {
        let want = fx[format!("layer_{kind}")].as_str().map(str::to_string);
        if *file != want {
            return Err(format!("{kind} file {file:?}, FloPy {want:?}"));
        }
    }
    Ok(())
}

/// After a run every named file exists, and each opens with its flors reader.
pub fn opened(o: &ModelOutput) -> usize {
    for f in o.files() {
        assert!(o.ws.join(f).exists(), "{f} was not written");
    }
    let mut opened = 0;
    if o.layer_files
        .iter()
        .any(|(k, f)| f.is_some() && k != "track" && k != "trackcsv")
    {
        assert!(!o.head().unwrap().is_empty());
        opened += 1;
    }
    if o.budget.is_some() {
        o.budget_file().unwrap();
        opened += 1;
    }
    assert!(
        !o.list_budget().unwrap().entries.is_empty(),
        "no budget table in {}",
        o.list
    );
    for name in &o.obs {
        let f = o.obs_file(name).unwrap();
        assert!(f.columns.len() > 1 && !f.data.is_empty(), "{name} is empty");
        opened += 1;
    }
    opened + 1
}
