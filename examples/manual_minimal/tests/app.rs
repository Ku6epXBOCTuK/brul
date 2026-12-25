use std::process::Command;

use brul::Value;
use brul_app_test::{DisplayCase, run};
use manual_minimal::capture::Scene;
use manual_minimal::state::{Control, State};

const SCENARIOS: [(&str, &str, u32); 5] = [
    ("idle", "home", 0),
    ("incremented", "home", 2),
    ("result", "result", 1),
    ("back", "home", 1),
    ("reset", "home", 0),
];

#[test]
fn typed_state_transitions() {
    let mut state = State::default();
    state.activate(Control::Increment);
    assert_eq!(state, State::Home { count: 1 });
    state.activate(Control::OpenResult);
    assert_eq!(state, State::Result { count: 1 });
    state.activate(Control::Back);
    assert_eq!(state, State::Home { count: 1 });
    state.activate(Control::OpenResult);
    state.activate(Control::Reset);
    assert_eq!(state, State::Home { count: 0 });
}

#[test]
fn scenarios_change_typed_state() {
    let dir = std::env::temp_dir().join(format!("manual-minimal-states-{}", std::process::id()));
    let captures = run::<Scene>(Some(&dir)).expect("headless capture");
    assert_eq!(captures.len(), SCENARIOS.len());
    let size = Scene::size();
    for (capture, (name, screen, count)) in captures.iter().zip(SCENARIOS) {
        assert_eq!(capture.name, name);
        assert_eq!(
            capture.state("screen").and_then(Value::as_text),
            Some(screen),
            "{name}: screen"
        );
        assert_eq!(
            capture.state("count"),
            Some(&Value::from(f64::from(count))),
            "{name}: count"
        );
        assert_eq!(
            capture.frame().len(),
            (size.width * size.height * 4) as usize,
            "{name}: frame size"
        );
    }
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn capture_cli_matches_reference_dimensions() {
    let dir = std::env::temp_dir().join(format!("manual-minimal-cli-{}", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_manual_minimal"))
        .arg("--capture")
        .arg(&dir)
        .output()
        .expect("run capture binary");
    assert!(
        output.status.success(),
        "capture failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let size = Scene::size();
    for (name, _, _) in SCENARIOS {
        let actual = std::fs::read(dir.join(format!("{name}.png"))).expect("captured png");
        let reference = Scene::expected(name);
        let decoded = image::load_from_memory_with_format(&actual, image::ImageFormat::Png)
            .expect("decode captured png")
            .into_rgba8();
        let expected = image::load_from_memory_with_format(reference, image::ImageFormat::Png)
            .expect("decode reference png")
            .into_rgba8();
        assert_eq!(
            decoded.dimensions(),
            (size.width, size.height),
            "{name}: size"
        );
        assert_eq!(
            decoded.dimensions(),
            expected.dimensions(),
            "{name}: reference size"
        );
    }
    std::fs::remove_dir_all(&dir).expect("cleanup");
}
