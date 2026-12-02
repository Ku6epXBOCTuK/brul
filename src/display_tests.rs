use std::cell::RefCell;
use std::rc::Rc;
use std::str::FromStr;
use std::time::Duration;

use brul_display_test::{Action, Display, Meta};
use brul_gui::{KeyModifiers, KeyPress, RawEvent, RawUiEvent, Size};
use brul_window::WindowCommand;

use crate::ui::AssemblyParts;
use crate::{
    Build, BuildParts, DispatchEvent, Error, RunError, Script, Services, Theme, Ui, WindowDef,
};

trait Generated {
    type Theme: Theme + FromStr;

    fn parse_theme(name: &str) -> Result<Self::Theme, <Self::Theme as FromStr>::Err>;
    fn windows() -> Vec<WindowDef<Self::Theme>>;
    fn names() -> &'static [&'static str];
    fn script() -> Option<Script>;
}

fn dispatch<T: Theme>(ui: &mut Ui<T>, events: &[DispatchEvent]) {
    // NOTE: display fixtures use kit widgets whose script events have no handler.
    match ui.dispatch(events) {
        Ok(_) | Err(RunError::Script(Error::UnknownFunction(_))) => {}
        Err(error) => panic!("dispatch: {error}"),
    }
}

fn dispatch_raw<T: Theme>(ui: &mut Ui<T>, events: &[RawUiEvent]) {
    match ui.dispatch_raw(events) {
        Ok(_) | Err(RunError::Script(Error::UnknownFunction(_))) => {}
        Err(error) => panic!("dispatch: {error}"),
    }
}

fn run_case<G: Generated>(name: &str, source: &str, expected: &[u8], expected_path: &str) {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let meta = Meta::parse(source).unwrap_or_else(|error| panic!("{name}: {error}"));
    let theme = meta.theme.as_deref().map(|value| {
        G::parse_theme(value).unwrap_or_else(|_| panic!("{name}: unknown theme {value}"))
    });
    let component = crate::run::generated_component(G::names(), G::script(), &[], graph)
        .expect("generated component");
    let services = Services::default();
    let mut build = Build::new(services.clone());
    let windows = G::windows();
    let window = &windows[0];
    let size = Size {
        width: window.config.settings.width,
        height: window.config.settings.height,
    };
    let view = window.view;
    let built = view(theme, &mut build, &component).expect("generated view");
    let BuildParts {
        queue,
        structures,
        components: nested,
        capabilities,
    } = build.finish();
    let commands = Rc::new(RefCell::new(Vec::<WindowCommand>::new()));
    let mut ui = Ui::assemble_with(
        Rc::clone(&component),
        built,
        view,
        theme,
        AssemblyParts {
            queue,
            structures,
            capabilities,
            nested,
            states: services.states,
            event_sink: None,
            clipboard: None,
        },
        Rc::clone(&commands),
        true,
    );
    ui.dispatch(&[]).expect("dispatch");
    ui.settle().expect("settle");

    let mut display = Display::new(size);
    ui.tree
        .borrow_mut()
        .layout(display.engine_mut(), size, 1.0)
        .expect("layout");

    for action in &meta.actions {
        match action {
            Action::Shot(label) => {
                let mut tree = ui.tree.borrow_mut();
                display.paint(&mut tree);
                display.shot(label);
            }
            Action::Hover(x, y) => {
                let events = ui
                    .tree
                    .borrow_mut()
                    .pointer_raw_moved(*x, *y)
                    .expect("hover");
                dispatch(&mut ui, &events);
                ui.settle().expect("settle");
            }
            Action::Press(x, y) => {
                let events = ui
                    .tree
                    .borrow_mut()
                    .pointer_raw_down(*x, *y)
                    .expect("press");
                dispatch(&mut ui, &events);
                ui.settle().expect("settle");
            }
            Action::Release(x, y) => {
                let events = ui
                    .tree
                    .borrow_mut()
                    .pointer_raw_up(*x, *y)
                    .expect("release");
                dispatch(&mut ui, &events);
                ui.settle().expect("settle");
            }
            Action::Leave => {
                let events = ui.tree.borrow_mut().pointer_raw_leave();
                dispatch(&mut ui, &events);
                ui.settle().expect("settle");
            }
            Action::Key(code) => {
                let events = [RawUiEvent::window(RawEvent::key(
                    KeyPress::from(code.as_str()),
                    KeyModifiers::default(),
                ))];
                dispatch_raw(&mut ui, &events);
                ui.settle().expect("settle");
            }
            Action::Advance(milliseconds) => {
                ui.tree
                    .borrow_mut()
                    .advance(Duration::from_millis(*milliseconds));
            }
            Action::Focus(id) => {
                ui.tree.borrow_mut().set_focused(Some(*id));
            }
            Action::Checked(id, checked) => {
                ui.tree.borrow_mut().set_checked(*id, *checked);
            }
            Action::Caret(id, _fragment, offset) => {
                ui.tree.borrow_mut().set_caret_position(*id, *offset);
            }
        }
    }

    display.finish(name, expected, expected_path);
}

macro_rules! display_cases {
    ($($name:ident),+ $(,)?) => {
        $(
            mod $name {
                include!(concat!(env!("OUT_DIR"), "/display_", stringify!($name), ".rs"));

                pub struct Case;

                impl super::Generated for Case {
                    type Theme = ThemeId;

                    fn parse_theme(value: &str) -> Result<Self::Theme, <Self::Theme as std::str::FromStr>::Err> {
                        value.parse()
                    }

                    fn windows() -> Vec<crate::WindowDef<Self::Theme>> {
                        windows()
                    }

                    fn names() -> &'static [&'static str] {
                        names()
                    }

                    fn script() -> Option<crate::Script> {
                        script()
                    }
                }
            }

            #[test]
            fn $name() {
                run_case::<$name::Case>(
                    stringify!($name),
                    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/display_brul/", stringify!($name), "/meta.txt")),
                    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/display_brul/", stringify!($name), "/expected.png")),
                    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/display_brul/", stringify!($name), "/expected.png"),
                );
            }
        )+
    };
}

display_cases! {
    button_dark,
    button_light,
    input_checkbox,
    card_dialog_tooltip,
}

#[test]
fn display_meta_has_no_size_line() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for dir in [
        "tests/fixtures/display_brul",
        "crates/brul-gui/tests/fixtures/display",
    ] {
        for entry in std::fs::read_dir(root.join(dir)).expect("display fixture dir") {
            let entry = entry.expect("display fixture entry");
            let meta = entry.path().join("meta.txt");
            if !meta.is_file() {
                continue;
            }
            let source = std::fs::read_to_string(&meta).expect("meta");
            assert!(
                !source
                    .lines()
                    .any(|line| { line.split_whitespace().next() == Some("size") }),
                "{}: size must come from the fixture owner, not meta.txt",
                meta.display()
            );
        }
    }
}
