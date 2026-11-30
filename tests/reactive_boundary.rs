use std::fs;
use std::path::{Path, PathBuf};

fn collect(dir: &Path, sites: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("directory") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "tests") {
                continue;
            }
            collect(&path, sites);
            continue;
        }
        if path.extension().is_none_or(|ext| ext != "rs")
            || path.file_name().is_some_and(|name| name == "tests.rs")
        {
            continue;
        }
        let source = fs::read_to_string(&path).expect("source");
        for _ in source.match_indices("brul_reactive::flush()") {
            sites.push(path.clone());
        }
    }
}

#[test]
fn reactive_flush_has_one_owner() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sites = Vec::new();
    collect(&root.join("src"), &mut sites);
    collect(&root.join("crates/brul-window/src"), &mut sites);

    assert_eq!(
        sites.len(),
        1,
        "reactive graph must be flushed at the frame boundary only: {sites:?}"
    );
    assert!(
        sites[0].ends_with("run.rs"),
        "unexpected owner: {:?}",
        sites[0]
    );
}
