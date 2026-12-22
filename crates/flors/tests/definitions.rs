//! Public surface: the embedded definition files and package validation.
use flors::{dfn, Array, Package, Value};

#[test]
fn all_definition_files_parse_and_render() {
    let specs = dfn::specs();
    assert_eq!(specs.len(), 130, "MODFLOW 6.8.2 ships 130 definition files");
    // These components take no input in MODFLOW 6.8.2: their definition files are empty.
    let empty = [
        "common",
        "exg-gwfgwe",
        "exg-gwfgwt",
        "exg-gwfprt",
        "sln-ems",
    ];
    for (name, spec) in specs {
        if empty.contains(&name.as_str()) {
            assert!(
                spec.blocks.is_empty(),
                "{name} gained blocks; update this list"
            );
            continue;
        }
        assert!(!spec.blocks.is_empty(), "{name} has no blocks");
        let text = Package::new(name, "x").unwrap().render();
        let has_options = spec.blocks.iter().any(|(b, _)| b == "options");
        assert_eq!(
            text.contains("BEGIN options"),
            has_options,
            "{name}: options block mismatch"
        );
    }
}

#[test]
fn misspelt_variable_is_refused() {
    let mut p = Package::new("gwf-npf", "m.npf").unwrap();
    let err = p.set("kk", Array::Const(1.0)).unwrap_err().to_string();
    assert!(err.contains("'kk' is not a variable of gwf-npf"), "{err}");
    assert!(err.contains("k33"), "error should list valid names: {err}");
}

#[test]
fn wrong_kind_is_refused() {
    let mut p = Package::new("gwf-npf", "m.npf").unwrap();
    assert!(p.set("k", Value::Str("sand".into())).is_err());
    assert!(p.set("save_flows", 3i64).is_err());
}

#[test]
fn record_member_must_be_set_through_its_record() {
    let mut p = Package::new("gwf-oc", "m.oc").unwrap();
    assert!(p.set("headfile", "m.hds").is_err());
}

#[test]
fn array_form_uses_list_file_type_and_switch() {
    let p = Package::new("gwf-rcha", "m.rcha").unwrap();
    assert_eq!(p.spec.ftype(), "RCH6");
    assert!(p.render().contains("READASARRAYS"));
    assert_eq!(dfn::spec("gwf-chd").unwrap().ftype(), "CHD6");
    assert_eq!(dfn::spec("gwf-chdg").unwrap().ftype(), "CHD6");
    assert_eq!(dfn::spec("sln-ims").unwrap().ftype(), "IMS6");
}
