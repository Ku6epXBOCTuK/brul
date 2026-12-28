use std::cell::RefCell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use brul_gui::{Widget, WidgetTree};
use brul_window::{
    Backend, Waker, WindowBody, WindowCommand, WindowConfig, WindowContent, WindowError, WindowKey,
    WindowSettings, run_windows,
};

fn main() -> Result<(), WindowError> {
    tracing_subscriber::fmt()
        .with_max_level(tracing_subscriber::filter::LevelFilter::INFO)
        .init();

    let first = WindowKey(1);
    let second = WindowKey(2);

    run_windows(
        first,
        move |key, _| {
            Ok(WindowConfig::from(WindowSettings {
                backend: Backend::Gpu,
                title: format!("probe {key}"),
                ..WindowSettings::default()
            }))
        },
        move |key, _, _| {
            Ok(WindowBody {
                content: WindowContent::Tree(Rc::new(RefCell::new(WidgetTree::new(Widget::text(
                    format!("probe {key}"),
                ))))),
                commands: Vec::new(),
                platform: None,
            })
        },
        |_, _| Ok(Vec::new()),
        |_| {},
        move |waker: Waker| {
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(100));
                waker.command(first, WindowCommand::Open(second));
                thread::sleep(Duration::from_millis(2000));
                waker.command(first, WindowCommand::Close);
                waker.command(second, WindowCommand::Close);
            });
        },
        || Ok(()),
    )
}
