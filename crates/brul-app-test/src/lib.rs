use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use brul::headless::Headless;
use brul::{
    Backend, Component, CoreError, Runtime, ThemeChannel, ThemeIndex, WindowDef, WindowKey,
};
use brul_display_test::{Action, Meta, apply_action, bless_enabled, compare_rgba, png_bytes};
use brul_gui::{Size, WidgetTree};
use brul_window::NoopPlatformBackendFactory;

#[derive(Debug, thiserror::Error)]
pub enum DisplayError {
    #[error("meta {scenario}: {message}")]
    Meta {
        scenario: &'static str,
        message: String,
    },
    #[error("headless capture requires the gpu backend")]
    Backend,
    #[error("display test requires a widget tree")]
    TreeExpected,
    #[error("runtime: {0}")]
    Runtime(#[from] brul::RunError),
    #[error("window: {0}")]
    Window(#[from] brul_window::WindowError),
    #[error("widgets: {0}")]
    Widgets(#[from] brul_gui::WidgetError),
    #[error("headless frame readback unavailable")]
    Readback,
    #[error("png: {0}")]
    Image(#[from] image::ImageError),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("fixture: {0}")]
    Fixture(String),
}

pub trait DisplayCase {
    type App: Default + 'static;

    fn window() -> WindowDef<Self::App>;

    fn seeds(component: &mut Component) -> Result<(), CoreError> {
        let _ = component;
        Ok(())
    }

    fn scenarios() -> Vec<(&'static str, &'static str)>;

    fn expected(name: &str) -> &'static [u8];

    fn theme() -> ThemeChannel {
        ThemeChannel::new(ThemeIndex::new(0))
    }

    fn size() -> Size {
        let settings = Self::window().config.settings;
        Size {
            width: settings.width,
            height: settings.height,
        }
    }
}

pub struct Capture {
    pub name: &'static str,
    frame: Vec<u8>,
    states: HashMap<String, String>,
}

impl Capture {
    pub fn state(&self, name: &str) -> Option<&str> {
        self.states.get(name).map(String::as_str)
    }

    pub fn frame(&self) -> &[u8] {
        &self.frame
    }
}

pub fn run<S: DisplayCase>(output: Option<&Path>) -> Result<Vec<Capture>, DisplayError> {
    let size = S::size();
    let key = WindowKey(0);
    let mut captures = Vec::new();

    for (scenario, source) in S::scenarios() {
        let meta =
            Meta::parse(source).map_err(|message| DisplayError::Meta { scenario, message })?;
        let window = S::window();
        if window.config.settings.backend != Backend::Gpu {
            return Err(DisplayError::Backend);
        }
        let mut runtime = Runtime::<S::App>::from_defs(
            vec![window],
            S::seeds,
            S::theme(),
            Arc::new(NoopPlatformBackendFactory),
        )?;
        let spec = runtime.create(key)?;
        drop(spec.commands);
        let mut headless = Headless::new(spec.config, size)?;
        let brul::NativeWindowContent::Tree(tree) = spec.content else {
            return Err(DisplayError::TreeExpected);
        };
        headless.layout(&mut tree.borrow_mut())?;
        headless.render(&mut tree.borrow_mut(), Duration::ZERO)?;
        let mut frame = Vec::new();

        for action in &meta.actions {
            step(&mut runtime, &tree, &mut headless, action, &mut frame)?;
        }

        let shots = (frame.len() / (size.width * size.height * 4) as usize) as u32;
        let frame_size = Size {
            width: size.width,
            height: size.height * shots.max(1),
        };
        let png = png_bytes(&frame_size, &frame);
        match output {
            Some(dir) => {
                std::fs::create_dir_all(dir)?;
                std::fs::write(dir.join(format!("{scenario}.png")), &png)?;
            }
            None => {
                if bless_enabled() {
                    let dir = std::env::var_os("CARGO_TARGET_DIR")
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("target"))
                        .join("brul-display")
                        .join("blessed");
                    std::fs::create_dir_all(&dir)?;
                    std::fs::write(dir.join(format!("{scenario}.png")), &png)?;
                } else {
                    compare_rgba(scenario, frame_size, &frame, S::expected(scenario))
                        .map_err(DisplayError::Fixture)?;
                }
            }
        }

        let component = runtime.component().borrow();
        let states = component
            .names()
            .iter()
            .filter_map(|name| {
                component
                    .state_text(name)
                    .ok()
                    .map(|value| ((*name).to_owned(), value))
            })
            .collect();
        captures.push(Capture {
            name: scenario,
            frame,
            states,
        });
    }

    Ok(captures)
}

fn step<A: 'static>(
    runtime: &mut Runtime<A>,
    tree: &std::rc::Rc<std::cell::RefCell<WidgetTree>>,
    headless: &mut Headless,
    action: &Action,
    frame: &mut Vec<u8>,
) -> Result<(), DisplayError> {
    let key = WindowKey(0);
    if let Action::Shot(_) = action {
        runtime.flush()?;
        headless.render(&mut tree.borrow_mut(), Duration::from_millis(16))?;
        frame.extend_from_slice(&headless.pixels().ok_or(DisplayError::Readback)?);
        return Ok(());
    }
    let events = apply_action(&mut tree.borrow_mut(), action)?;
    if !events.is_empty() {
        runtime.dispatch(key, &events)?;
    }
    runtime.flush()?;
    headless.sync(&mut tree.borrow_mut(), Duration::ZERO)?;
    Ok(())
}
