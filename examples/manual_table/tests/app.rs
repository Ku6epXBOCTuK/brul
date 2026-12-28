use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use brul::gui::{KeyCode, KeyModifiers, KeyPress, NamedKey, Paint, Size, WidgetId, WidgetTree};
use brul::headless::Headless;
use brul::{Runtime, ThemeChannel, ThemeIndex, WindowKey};
use brul_app_test::{DisplayCase, run};
use brul_display_test::{Action, apply_action};
use brul_window::NoopPlatformBackendFactory;
use manual_table::app::TableAppState;
use manual_table::capture::Scene;
use manual_table::layout::{
    BODY_HEIGHT, BODY_Y, COLOR_FOCUS, COLOR_HOVER, COLOR_ROW_A, COLOR_ROW_B, GRID_VERTICAL_BORDER,
    HEIGHT, ROW_HEIGHT, SLOTS, WIDTH, cell_id,
};
use manual_table::model::{Column, TableModel};

const MAX_SCROLL: i64 = 100_000 * 34 - BODY_HEIGHT as i64 + GRID_VERTICAL_BORDER as i64;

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
        assert_eq!(capture.state("rows"), Some("100000"), "{name}: rows");
        assert_eq!(
            capture.state("scroll"),
            Some(scroll.to_string().as_str()),
            "{name}: scroll"
        );
        assert_eq!(capture.state("focus"), Some(focus), "{name}: focus");
        assert_eq!(capture.state("sort"), Some(sort), "{name}: sort");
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

#[test]
fn one_header_click_sorts_once() {
    let (mut runtime, tree, mut headless) = setup();
    step(&mut runtime, &tree, &mut headless, Action::Hover(430, 236));
    step(&mut runtime, &tree, &mut headless, Action::Press(430, 236));
    step(
        &mut runtime,
        &tree,
        &mut headless,
        Action::Release(430, 236),
    );
    assert_eq!(
        runtime.component().borrow().state_text("sort").as_deref(),
        Ok("title-asc")
    );
}

#[test]
fn navigation_stress_does_not_hang() {
    let (done, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut runtime, tree, mut headless) = setup();
        for round in 0..30 {
            let x = 100 + (round % 5) * 120;
            let y = BODY_Y + 20 + (round % 7) * ROW_HEIGHT as i32;
            for action in [
                Action::Hover(x, y),
                Action::Press(x, y),
                Action::Release(x, y),
                Action::Key(KeyPress::from("PageDown"), KeyModifiers::default()),
                Action::Wheel(400, BODY_Y + 100, -240),
                Action::Key(KeyPress::from("PageUp"), KeyModifiers::default()),
                Action::Key(KeyPress::from("Escape"), KeyModifiers::default()),
            ] {
                step(&mut runtime, &tree, &mut headless, action);
                let _ = headless.render_if_dirty(&mut tree.borrow_mut(), Duration::ZERO);
            }
        }
        let _ = done.send(());
    });
    rx.recv_timeout(Duration::from_secs(20))
        .expect("navigation stress did not finish");
}

fn scroll_offset(runtime: &Runtime<TableAppState>) -> f64 {
    runtime
        .component()
        .borrow()
        .state_text("scroll")
        .expect("scroll")
        .parse()
        .expect("scroll number")
}

fn step(
    runtime: &mut Runtime<TableAppState>,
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

fn setup() -> (Runtime<TableAppState>, Rc<RefCell<WidgetTree>>, Headless) {
    let mut headless = Headless::new(
        Scene::window().config,
        Size {
            width: WIDTH,
            height: HEIGHT,
        },
    )
    .expect("headless");
    let mut runtime = Runtime::from_defs(
        vec![Scene::window()],
        |component| Scene::seeds(component, &()),
        ThemeChannel::new(ThemeIndex::new(0)),
        Arc::new(NoopPlatformBackendFactory),
        Some(headless.gpu().clone()),
    )
    .expect("runtime");
    let body = runtime.create(WindowKey(0), None).expect("window");
    drop(body.commands);
    let brul::NativeWindowContent::Tree(tree) = body.content else {
        panic!("display test requires a widget tree");
    };
    headless.layout(&mut tree.borrow_mut()).expect("layout");
    headless
        .render(&mut tree.borrow_mut(), Duration::ZERO)
        .expect("render");
    (runtime, tree, headless)
}

fn press_key(
    runtime: &mut Runtime<TableAppState>,
    tree: &Rc<RefCell<WidgetTree>>,
    headless: &mut Headless,
    code: KeyCode,
    expected_scroll: f64,
) -> WidgetId {
    step(
        runtime,
        tree,
        headless,
        Action::Key(
            KeyPress {
                code,
                physical: None,
            },
            KeyModifiers::default(),
        ),
    );
    assert_eq!(scroll_offset(runtime), expected_scroll);
    let focused = tree.borrow().focused_id().expect("focused cell");
    let rect = tree.borrow().rect(focused).expect("cell rect");
    assert!(
        rect.y >= BODY_Y && rect.y + rect.height as i32 <= BODY_Y + BODY_HEIGHT as i32,
        "focused cell {focused:?} outside body: {rect:?}"
    );
    focused
}

#[test]
fn wheel_direction_and_note_exclusion() {
    let (mut runtime, tree, mut headless) = setup();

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
fn cell_navigation_scrolls_selected_cell_into_view() {
    let (mut runtime, tree, mut headless) = setup();
    let y = BODY_Y + ROW_HEIGHT as i32 / 2;
    for action in [
        Action::Hover(40, y),
        Action::Press(40, y),
        Action::Release(40, y),
    ] {
        step(&mut runtime, &tree, &mut headless, action);
    }
    assert_eq!(
        runtime.component().borrow().state_text("focus").as_deref(),
        Ok("cell")
    );
    assert_eq!(scroll_offset(&runtime), 0.0);

    let page = (BODY_HEIGHT / ROW_HEIGHT) as i32;
    let row = ROW_HEIGHT as i32;
    let body = (BODY_HEIGHT - GRID_VERTICAL_BORDER) as i32;
    let focused = press_key(
        &mut runtime,
        &tree,
        &mut headless,
        KeyCode::Named(NamedKey::PageDown),
        ((page + 1) * row - body) as f64,
    );
    assert_eq!(focused, cell_id(page as usize, Column::Id.index()));

    let focused = press_key(
        &mut runtime,
        &tree,
        &mut headless,
        KeyCode::Named(NamedKey::PageDown),
        ((2 * page + 1) * row - body) as f64,
    );
    assert_eq!(focused, cell_id(page as usize, Column::Id.index()));

    let focused = press_key(
        &mut runtime,
        &tree,
        &mut headless,
        KeyCode::Named(NamedKey::PageUp),
        (page * row) as f64,
    );
    assert_eq!(focused, cell_id(0, Column::Id.index()));

    let focused = press_key(
        &mut runtime,
        &tree,
        &mut headless,
        KeyCode::Named(NamedKey::ArrowRight),
        (page * row) as f64,
    );
    assert_eq!(focused, cell_id(0, Column::Title.index()));

    let focused = press_key(
        &mut runtime,
        &tree,
        &mut headless,
        KeyCode::Named(NamedKey::PageDown),
        ((2 * page + 1) * row - body) as f64,
    );
    assert_eq!(focused, cell_id(page as usize, Column::Title.index()));

    let focused = press_key(
        &mut runtime,
        &tree,
        &mut headless,
        KeyCode::Named(NamedKey::End),
        MAX_SCROLL as f64,
    );
    assert_eq!(focused, cell_id(page as usize, Column::Title.index()));

    let focused = press_key(
        &mut runtime,
        &tree,
        &mut headless,
        KeyCode::Named(NamedKey::Home),
        0.0,
    );
    assert_eq!(focused, cell_id(0, Column::Title.index()));
}

fn assert_hover_matches_cursor(tree: &Rc<RefCell<WidgetTree>>, x: i32, y: i32) {
    let tree = tree.borrow();
    let hit = tree.hit(x, y).expect("hit");
    assert!(hit.is_some(), "cursor outside the window");
    for slot in 0..SLOTS {
        for column in Column::ALL {
            let id = cell_id(slot, column.index());
            assert_eq!(
                tree.hovered(id),
                hit == Some(id),
                "hover mismatch at {id:?}"
            );
        }
    }
}

#[test]
fn hover_follows_the_cursor_when_keyboard_navigation_scrolls() {
    let (mut runtime, tree, mut headless) = setup();
    let (x, y) = (40, BODY_Y + ROW_HEIGHT as i32 + ROW_HEIGHT as i32 / 2);
    for action in [
        Action::Hover(x, y),
        Action::Press(x, y),
        Action::Release(x, y),
    ] {
        step(&mut runtime, &tree, &mut headless, action);
    }
    assert_hover_matches_cursor(&tree, x, y);

    for code in [
        KeyCode::Named(NamedKey::End),
        KeyCode::Named(NamedKey::PageUp),
        KeyCode::Named(NamedKey::ArrowDown),
        KeyCode::Named(NamedKey::Home),
    ] {
        step(
            &mut runtime,
            &tree,
            &mut headless,
            Action::Key(
                KeyPress {
                    code,
                    physical: None,
                },
                KeyModifiers::default(),
            ),
        );
        assert_hover_matches_cursor(&tree, x, y);
    }
}

#[test]
fn hover_clears_when_the_cursor_leaves_the_body_before_scrolling() {
    let (mut runtime, tree, mut headless) = setup();
    let (x, y) = (40, BODY_Y + ROW_HEIGHT as i32 / 2);
    for action in [
        Action::Hover(x, y),
        Action::Press(x, y),
        Action::Release(x, y),
        Action::Hover(120, 80),
        Action::Key(
            KeyPress {
                code: KeyCode::Named(NamedKey::End),
                physical: None,
            },
            KeyModifiers::default(),
        ),
    ] {
        step(&mut runtime, &tree, &mut headless, action);
    }
    let tree = tree.borrow();
    for slot in 0..SLOTS {
        for column in Column::ALL {
            assert!(!tree.hovered(cell_id(slot, column.index())));
        }
    }
}

fn assert_focus_and_hover_styles(tree: &Rc<RefCell<WidgetTree>>, x: i32, y: i32) {
    let hit = tree.borrow().hit(x, y).expect("hit");
    let focused = tree.borrow().focused_id().expect("focused cell");
    let mut tree = tree.borrow_mut();
    let scene = tree.snapshot().expect("snapshot");
    assert_eq!(
        scene.item(focused).expect("focused").style.background,
        Paint::Color(COLOR_FOCUS),
        "focused cell background"
    );
    for slot in 0..SLOTS {
        for column in Column::ALL {
            let id = cell_id(slot, column.index());
            let item = scene.item(id).expect("cell");
            assert_eq!(item.state.focused, id == focused, "focus flag at {id:?}");
            let expected = if id == focused {
                Paint::Color(COLOR_FOCUS)
            } else if hit == Some(id) {
                Paint::Color(COLOR_HOVER)
            } else {
                Paint::Color(if slot % 2 == 0 {
                    COLOR_ROW_A
                } else {
                    COLOR_ROW_B
                })
            };
            assert_eq!(item.style.background, expected, "background at {id:?}");
        }
    }
}

#[test]
fn focus_style_follows_keyboard_navigation_and_differs_from_hover() {
    let (mut runtime, tree, mut headless) = setup();
    let (x, y) = (40, BODY_Y + ROW_HEIGHT as i32 + ROW_HEIGHT as i32 / 2);
    for action in [
        Action::Hover(x, y),
        Action::Press(x, y),
        Action::Release(x, y),
    ] {
        step(&mut runtime, &tree, &mut headless, action);
    }
    assert_focus_and_hover_styles(&tree, x, y);

    let mut separate = false;
    for code in [
        KeyCode::Named(NamedKey::End),
        KeyCode::Named(NamedKey::PageUp),
        KeyCode::Named(NamedKey::ArrowDown),
        KeyCode::Named(NamedKey::Home),
        KeyCode::Named(NamedKey::ArrowRight),
    ] {
        step(
            &mut runtime,
            &tree,
            &mut headless,
            Action::Key(
                KeyPress {
                    code,
                    physical: None,
                },
                KeyModifiers::default(),
            ),
        );
        assert_focus_and_hover_styles(&tree, x, y);
        separate |= tree.borrow().focused_id() != tree.borrow().hit(x, y).expect("hit");
    }
    assert!(separate, "focus and hover never separated");
}

#[test]
fn focus_clears_when_the_selected_row_leaves_the_viewport() {
    let (mut runtime, tree, mut headless) = setup();
    let (x, y) = (40, BODY_Y + ROW_HEIGHT as i32 / 2);
    for action in [
        Action::Hover(x, y),
        Action::Press(x, y),
        Action::Release(x, y),
        Action::Wheel(x, y, 100_000),
    ] {
        step(&mut runtime, &tree, &mut headless, action);
    }
    assert_eq!(tree.borrow().focused_id(), None);
    {
        let mut guard = tree.borrow_mut();
        let scene = guard.snapshot().expect("snapshot");
        for slot in 0..SLOTS {
            for column in Column::ALL {
                let id = cell_id(slot, column.index());
                let item = scene.item(id).expect("cell");
                assert!(!item.state.focused, "focus flag at {id:?}");
                assert_ne!(
                    item.style.background,
                    Paint::Color(COLOR_FOCUS),
                    "focus background at {id:?}"
                );
            }
        }
    }

    step(
        &mut runtime,
        &tree,
        &mut headless,
        Action::Wheel(x, y, -100_000),
    );
    assert_eq!(
        tree.borrow().focused_id(),
        Some(cell_id(0, Column::Id.index()))
    );
    assert_focus_and_hover_styles(&tree, x, y);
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
