//! Embed every MODFLOW 6 definition file in the library, so the binary needs no data folder.
use std::fs;
use std::path::Path;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("dfn");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<String> = fs::read_dir(&dir)
        .expect("dfn folder")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".dfn"))
        .collect();
    names.sort();
    let mut out = String::from("/// (component name, definition file text) for every MODFLOW 6 component.\npub static DFN_FILES: &[(&str, &str)] = &[\n");
    for n in &names {
        let stem = n.trim_end_matches(".dfn");
        let path = dir.join(n);
        out.push_str(&format!(
            "    ({stem:?}, include_str!({:?})),\n",
            path.display().to_string()
        ));
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("dfn_table.rs");
    fs::write(dest, out).unwrap();
}
