use std::process::Command;

use brul_app_test::{DisplayCase, run};
use manual_empty::capture::Scene;

#[test]
fn raw_scenario_matches_clear_color_fixture() {
    let captures = run::<Scene>(None).expect("headless capture");
    assert_eq!(captures.len(), 1);
    assert_eq!(captures[0].name, "empty");
    assert!(captures[0].state("any").is_none());
    let size = Scene::size();
    assert_eq!(
        captures[0].frame().len(),
        (size.width * size.height * 4) as usize
    );
    for pixel in captures[0].frame().as_chunks::<4>().0 {
        assert_eq!(*pixel, [20, 25, 36, 255]);
    }
}

#[test]
fn capture_cli_matches_reference_dimensions() {
    let dir = std::env::temp_dir().join(format!("manual-empty-cli-{}", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_manual_empty"))
        .arg("--capture")
        .arg(&dir)
        .output()
        .expect("run capture binary");
    assert!(
        output.status.success(),
        "capture failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let actual = std::fs::read(dir.join("empty.png")).expect("captured png");
    let decoded = image::load_from_memory_with_format(&actual, image::ImageFormat::Png)
        .expect("decode captured png")
        .into_rgba8();
    let expected =
        image::load_from_memory_with_format(Scene::expected("empty"), image::ImageFormat::Png)
            .expect("decode reference png")
            .into_rgba8();
    assert_eq!(decoded.dimensions(), (640, 480));
    assert_eq!(decoded.dimensions(), expected.dimensions());
    for pixel in decoded.as_raw().as_chunks::<4>().0 {
        assert_eq!(*pixel, [20, 25, 36, 255]);
    }
    std::fs::remove_dir_all(&dir).expect("cleanup");
}
