use std::fs;
use std::path::Path;

#[test]
fn examples_use_the_shared_launcher() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut checked = 0;

    for entry in fs::read_dir(root).expect("examples directory") {
        let path = entry.expect("entry").path().join("src/main.rs");
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };

        assert!(
            source.contains("brul::Example::new") || source.contains("brul::RawExample::new"),
            "{path:?} does not use the shared launcher"
        );
        assert!(
            !source.contains("logging::init"),
            "{path:?} initializes logging on its own"
        );
        assert!(
            !source.contains("BRUL_EXAMPLE_BACKEND"),
            "{path:?} reads the backend override on its own"
        );
        checked += 1;
    }

    assert!(checked >= 7, "only {checked} examples were checked");
}
