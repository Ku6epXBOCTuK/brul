use std::fs;
use std::path::Path;

const SERVICE: &str = r#"use @palette from "brul:palette";"#;

const CONSUMERS: [&str; 9] = [
    "examples/hello/src/window.brul",
    "examples/vim_input/src/window.brul",
    "examples/password_input/src/window.brul",
    "examples/pin_input/src/window.brul",
    "tests/fixtures/display_brul/button_dark/window.brul",
    "tests/fixtures/display_brul/button_light/window.brul",
    "tests/fixtures/display_brul/input_checkbox/window.brul",
    "tests/fixtures/display_brul/card_dialog_tooltip/window.brul",
    "examples/gallery/build.rs",
];

#[test]
fn every_palette_consumer_uses_the_shared_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for relative in CONSUMERS {
        let path = root.join(relative);
        let text = fs::read_to_string(&path).expect("palette consumer source");
        if relative.ends_with("gallery/build.rs") {
            assert!(
                text.contains("brul::build::kit_palette_path()"),
                "{relative} does not use the shared palette path"
            );
        } else {
            assert!(text.contains(SERVICE), "{relative} does not use {SERVICE}");
            assert!(
                !text.contains("theme dark {") && !text.contains("theme light {"),
                "{relative} declares a local palette"
            );
        }
    }
}
