use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use brul::headless::{Headless, RawHeadless};
use brul::{
    Backend, Component, CoreError, DispatchEvent, Event, FunctionName, RawDraw, RawRuntime,
    RawWindowDef, Runtime, ThemeChannel, ThemeIndex, TimerOwner, UiEvent, WindowDef, WindowKey,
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
    type Scene: 'static;

    fn scene(name: &'static str) -> Self::Scene;

    fn window() -> WindowDef<Self::App>;

    fn seeds(component: &mut Component, scene: &Self::Scene) -> Result<(), CoreError> {
        let _ = (component, scene);
        Ok(())
    }

    fn scenarios() -> Vec<(&'static str, &'static str)>;

    fn expected(name: &str) -> &'static [u8];

    fn compare(name: &str, size: Size, actual: &[u8], expected: &[u8]) -> Result<(), String> {
        compare_rgba(name, size, actual, expected)
    }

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

enum Content<A: 'static> {
    Tree {
        runtime: Runtime<A>,
        tree: Rc<RefCell<WidgetTree>>,
        headless: Box<Headless>,
    },
    Raw {
        draw: Box<dyn RawDraw>,
        headless: RawHeadless,
    },
}

impl<A: Default + 'static> Content<A> {
    fn from_window<S: DisplayCase<App = A>>(
        window: WindowDef<A>,
        source: &str,
        scenario: &'static str,
        size: Size,
    ) -> Result<(Meta, Self), DisplayError> {
        let key = WindowKey(0);
        let scene = S::scene(scenario);
        match window.content {
            brul::WindowContent::Tree { .. } => {
                let meta = Meta::parse(source)
                    .map_err(|message| DisplayError::Meta { scenario, message })?;
                let config = window.config.clone();
                let mut headless = Box::new(Headless::new(config, size)?);
                let mut runtime = Runtime::<A>::from_defs(
                    vec![window],
                    move |component| S::seeds(component, &scene),
                    S::theme(),
                    Arc::new(NoopPlatformBackendFactory),
                    Some(headless.gpu().clone()),
                )?;
                let (_, tree) = runtime.create_tree(key)?;
                headless.layout(&mut tree.borrow_mut())?;
                Ok((
                    meta,
                    Self::Tree {
                        runtime,
                        tree,
                        headless,
                    },
                ))
            }
            brul::WindowContent::Raw(_) => {
                let meta = Meta::parse_shots(source)
                    .map_err(|message| DisplayError::Meta { scenario, message })?;
                let def = RawWindowDef::try_from(window)?;
                let mut runtime = RawRuntime::<A>::with_app(vec![def], Rc::new(A::default()))?;
                let (config, draw) = runtime.create_raw(key)?;
                let headless = RawHeadless::new(config, size)?;
                Ok((meta, Self::Raw { draw, headless }))
            }
        }
    }

    fn step(&mut self, action: &Action, frame: &mut Vec<u8>) -> Result<(), DisplayError> {
        match self {
            Self::Tree {
                runtime,
                tree,
                headless,
            } => step_tree(runtime, tree, headless.as_mut(), action, frame),
            Self::Raw { draw, headless } => {
                if let Action::Shot(_) = action {
                    headless.render_raw(draw.as_mut())?;
                    frame.extend_from_slice(&headless.pixels().ok_or(DisplayError::Readback)?);
                }
                Ok(())
            }
        }
    }

    fn states(&self) -> HashMap<String, String> {
        let Self::Tree { runtime, .. } = self else {
            return HashMap::new();
        };
        let component = runtime.component().borrow();
        component
            .names()
            .iter()
            .filter_map(|name| {
                component
                    .state_text(name)
                    .ok()
                    .map(|value| ((*name).to_owned(), value))
            })
            .collect()
    }
}

pub fn run<S: DisplayCase>(output: Option<&Path>) -> Result<Vec<Capture>, DisplayError> {
    let size = S::size();
    let mut captures = Vec::new();

    for (scenario, source) in S::scenarios() {
        let window = S::window();
        if window.config.settings.backend != Backend::Gpu {
            return Err(DisplayError::Backend);
        }
        let (meta, mut content) =
            Content::<S::App>::from_window::<S>(window, source, scenario, size)?;
        let mut frame = Vec::new();

        for action in &meta.actions {
            content.step(action, &mut frame)?;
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
                    S::compare(scenario, frame_size, &frame, S::expected(scenario))
                        .map_err(DisplayError::Fixture)?;
                }
            }
        }

        captures.push(Capture {
            name: scenario,
            frame,
            states: content.states(),
        });
    }

    Ok(captures)
}

fn step_tree<A: 'static>(
    runtime: &mut Runtime<A>,
    tree: &Rc<RefCell<WidgetTree>>,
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
    if let Action::Tick = action {
        let event = DispatchEvent::Semantic(UiEvent::window(Event::timer(
            TimerOwner::new(0),
            FunctionName::from("tick"),
        )));
        runtime.dispatch(key, &[event])?;
        runtime.flush()?;
        headless.sync(&mut tree.borrow_mut(), Duration::ZERO)?;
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
