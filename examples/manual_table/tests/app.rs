use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use brul::gui::{Size, WidgetTree};
use brul::headless::Headless;
use brul::{Runtime, ThemeChannel, ThemeIndex, Value, WindowKey};
use brul_app_test::{DisplayCase, run};
use brul_display_test::{Action, apply_action};
use brul_window::NoopPlatformBackendFactory;
use manual_table::capture::Scene;
use manual_table::layout::{HEIGHT, WIDTH};
use manual_table::model::{Column, TableModel};

const MAX_SCROLL: i64 = 100_000 * 34 - 424;

const SCENARIOS: [(&str, &str, &str, i64); 12] = [
    ("table", "note", "none", 0),
    ("table-hover", "note", "none", 0),
    ("table-scrolled", "note", "none", MAX_SCROLL),
    ("table-sorted", "note", "title-desc", 0),
    ("note-selection", "note", "none", 0),
    ("note-ime-preedit", "note", "none", 0),
    ("note-ime-commit", "note", "none", 0),
    ("cell-edit", "cell", "none", 0),
    ("cell-edit-value", "cell", "none", 0),
    ("cell-edit-status", "cell", "none", 0),
    ("buttons-focus", "sort-button", "none", 0),
    ("button-active", "note", "none", 0),
];

#[test]
fn model_sorts_adds_deletes_and_edits_rows() {
    let mut model = TableModel::generate(100);
    assert_eq!(model.row_count(), 100);

    model.sort_by(Column::Title);
    assert_eq!(model.sort_order(), Some((Column::Title, false)));
    let first = model.row_at_view(0).expect("first row");
    model.sort_by(Column::Title);
    assert_eq!(model.sort_order(), Some((Column::Title, true)));
    assert_eq!(model.row_at_view(99), Some(first));

    let added = model.add_row();
    assert_eq!(model.row_count(), 101);
    assert_eq!(model.view_index(added), Some(100));
    assert!(model.set_cell(added, Column::Title, "Edited note".to_owned()));
    assert_eq!(
        model.cell(added, Column::Title).as_deref(),
        Some("Edited note")
    );
    assert!(model.delete_row(added));
    assert_eq!(model.row_count(), 100);
    assert!(!model.has_row(added));
}

#[test]
fn scenarios_project_observable_state() {
    let dir = std::env::temp_dir().join(format!("manual-table-states-{}", std::process::id()));
    let captures = run::<Scene>(Some(&dir)).expect("headless capture");
    assert_eq!(captures.len(), SCENARIOS.len());
    for (capture, (name, focus, sort, scroll)) in captures.iter().zip(SCENARIOS) {
        assert_eq!(capture.name, name);
        assert_eq!(
            capture.state("rows"),
            Some(&Value::from(100_000.0)),
            "{name}: rows"
        );
        assert_eq!(
            capture.state("scroll"),
            Some(&Value::from(scroll as f64)),
            "{name}: scroll"
        );
        assert_eq!(
            capture.state("focus").and_then(Value::as_text),
            Some(focus),
            "{name}: focus"
        );
        assert_eq!(
            capture.state("sort").and_then(Value::as_text),
            Some(sort),
            "{name}: sort"
        );
        assert_eq!(
            capture.frame().len(),
            (WIDTH * HEIGHT * 4) as usize,
            "{name}: frame size"
        );
    }
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn incremental_captures_match_full_frame_fixtures() {
    run::<Scene>(None).expect("headless fixture comparison");
}

fn scroll_offset(runtime: &Runtime) -> f64 {
    match runtime.component().borrow().read("scroll") {
        Ok(Value::Number(value)) => value,
        other => panic!("scroll: {other:?}"),
    }
}

fn step(
    runtime: &mut Runtime,
    tree: &Rc<RefCell<WidgetTree>>,
    headless: &mut Headless,
    action: Action,
) {
    let key = WindowKey(0);
    let events = apply_action(&mut tree.borrow_mut(), &action).expect("apply action");
    if !events.is_empty() {
        runtime.dispatch(key, &events).expect("dispatch");
    }
    runtime.flush().expect("flush");
    headless
        .sync(&mut tree.borrow_mut(), Duration::ZERO)
        .expect("sync");
}

#[test]
fn wheel_direction_and_note_exclusion() {
    let key = WindowKey(0);
    let mut runtime = Runtime::from_defs(
        vec![Scene::window()],
        None,
        Scene::names(),
        ThemeChannel::new(ThemeIndex::new(0)),
        &Scene::seeds(),
        None,
        Arc::new(NoopPlatformBackendFactory),
    )
    .expect("runtime");
    let spec = runtime.create(key).expect("window");
    drop(spec.commands);
    let mut headless = Headless::new(
        spec.config,
        Size {
            width: WIDTH,
            height: HEIGHT,
        },
    )
    .expect("headless");
    let tree = spec.tree;
    headless.layout(&mut tree.borrow_mut()).expect("layout");
    headless
        .render(&mut tree.borrow_mut(), Duration::ZERO)
        .expect("render");

    step(&mut runtime, &tree, &mut headless, Action::Hover(430, 400));
    step(
        &mut runtime,
        &tree,
        &mut headless,
        Action::Wheel(430, 400, 100),
    );
    assert_eq!(
        scroll_offset(&runtime),
        100.0,
        "wheel down increases scroll"
    );
    step(
        &mut runtime,
        &tree,
        &mut headless,
        Action::Wheel(430, 400, -40),
    );
    assert_eq!(scroll_offset(&runtime), 60.0, "wheel up decreases scroll");
    step(
        &mut runtime,
        &tree,
        &mut headless,
        Action::Wheel(120, 80, 10_000),
    );
    assert_eq!(
        scroll_offset(&runtime),
        60.0,
        "wheel over the note does not scroll the table"
    );
}

#[test]
fn capture_cli_matches_reference_dimensions() {
    let dir = std::env::temp_dir().join(format!("manual-table-cli-{}", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_manual_table"))
        .arg("--backend")
        .arg("gpu")
        .arg("--capture")
        .arg(&dir)
        .output()
        .expect("run capture binary");
    assert!(
        output.status.success(),
        "capture failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (name, _, _, _) in SCENARIOS {
        let actual = std::fs::read(dir.join(format!("{name}.png"))).expect("captured png");
        let decoded = image::load_from_memory_with_format(&actual, image::ImageFormat::Png)
            .expect("decode captured png")
            .into_rgba8();
        assert_eq!(decoded.dimensions(), (WIDTH, HEIGHT), "{name}: size");
        let reference = std::fs::read(format!(
            "{}/fixtures/reference/{name}.png",
            env!("CARGO_MANIFEST_DIR")
        ))
        .expect("reference png");
        let expected = image::load_from_memory_with_format(&reference, image::ImageFormat::Png)
            .expect("decode reference png")
            .into_rgba8();
        assert_eq!(
            decoded.dimensions(),
            expected.dimensions(),
            "{name}: reference size"
        );
    }
    std::fs::remove_dir_all(&dir).expect("cleanup");
}
