use std::fs;
use std::path::PathBuf;

fn manifest() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    fs::read_to_string(path).expect("manifest")
}

#[test]
fn window_runtime_is_not_a_codegen_dependency() {
    let manifest = manifest();
    let mut section = "";
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            section = trimmed;
            continue;
        }
        let is_brul_window = trimmed == "brul-window"
            || trimmed.starts_with("brul-window ")
            || trimmed.starts_with("brul-window=")
            || trimmed.starts_with("brul-window\t");
        if matches!(section, "[dependencies]" | "[build-dependencies]") && is_brul_window {
            panic!("brul-codegen must not depend on brul-window: {trimmed}");
        }
    }
}
