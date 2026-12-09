use std::fs;
use std::path::{Path, PathBuf};

use brul_codegen::parse_source;

const SERVICE: &str = r#"use @palette from "palette";"#;

fn root(path: &Path) {
    let text = fs::read_to_string(path).expect("palette consumer source");
    parse_source(&text).unwrap_or_else(|error| panic!("{}: {}", path.display(), error.message()));
}

fn generated_root(path: &Path) {
    let text = fs::read_to_string(path).expect("palette consumer source");
    assert!(
        text.contains(SERVICE),
        "{} does not use {SERVICE}",
        path.display()
    );
    assert!(
        !text.contains("theme dark {") && !text.contains("theme light {"),
        "{} declares a local palette",
        path.display()
    );
}

fn directories(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .expect("root directory")
        .map(|entry| entry.expect("root entry").path())
        .filter(|path| path.is_dir())
        .collect()
}

#[test]
fn every_example_and_fixture_has_a_theme_source() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));

    let examples = directories(&repo.join("examples"));
    assert!(!examples.is_empty(), "no examples found");
    for dir in examples {
        if dir
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("manual_"))
        {
            continue;
        }
        let window = dir.join("src/window.brul");
        if window.is_file() {
            root(&window);
            continue;
        }
        let build = dir.join("build.rs");
        assert!(build.is_file(), "{dir:?} has no root source");
        generated_root(&build);
    }

    let fixtures: Vec<_> = directories(&repo.join("tests/fixtures/display_brul"))
        .into_iter()
        .filter(|dir| dir.join("window.brul").is_file())
        .collect();
    assert!(!fixtures.is_empty(), "no display fixtures found");
    for dir in fixtures {
        root(&dir.join("window.brul"));
    }
}
