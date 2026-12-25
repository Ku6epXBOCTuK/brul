use std::sync::Arc;
use std::time::{Duration, Instant};

use brul_gui::{
    DispatchEvent, Event, ImeKind, KeyCode, KeyPress, NamedKey, RawEvent, RawUiEvent, UiEvent,
};
use log::{debug, trace, warn};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::window::{
    ImeCapabilities, ImeEnableRequest, ImeRequest, ImeRequestData, Window, WindowId,
};

use crate::input::{ImeEvent, Input, WheelDelta, event_input, point, window_input};
use crate::surface::{DragState, Surface};
use crate::window::WindowError;

use super::{Step, TreeApp};

const SLOW_INPUT: Duration = Duration::from_millis(50);

#[cfg(debug_assertions)]
fn debug_events(tree: &brul_gui::WidgetTree, events: &[DispatchEvent]) -> String {
    events
        .iter()
        .map(|event| {
            let payload = match event {
                DispatchEvent::Raw(event) => format!("{:?}", event.event),
                DispatchEvent::Semantic(event) => format!("{:?}", event.event),
            };
            format!("{} {}", tree.debug_target(event.target()), payload)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

impl<E> TreeApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    pub(crate) fn event(&mut self, window_id: WindowId, event: &WindowEvent) -> Step {
        let Some(window) = self
            .window
            .as_ref()
            .filter(|window| window.id() == window_id)
        else {
            return Step::Continue;
        };
        let window = Arc::clone(window);

        if matches!(
            event,
            WindowEvent::RedrawRequested | WindowEvent::Occluded(false)
        ) {
            self.redraw_pending = true;
        }
        let input = window_input(event).or_else(|| event_input(event));
        match &input {
            Some(Input::Moved(..)) => trace!("window input: {input:?}"),
            Some(_) => debug!("window input: {input:?}"),
            None => {}
        }
        let started = Instant::now();
        let step = match input {
            Some(Input::Exit) => self.dispatch_events(
                &window,
                vec![DispatchEvent::Semantic(UiEvent::window(Event::close()))],
            ),
            Some(input) => {
                let step = self.handle(&window, input);
                self.sync_ime(window.as_ref());
                step
            }
            None => Step::Continue,
        };
        let elapsed = started.elapsed();
        if elapsed >= SLOW_INPUT {
            warn!("input took too long: {elapsed:?}");
        }
        step
    }

    pub(super) fn handle(&mut self, surface: &dyn Surface, input: Input) -> Step {
        if self.engine.is_some() && !self.tree.borrow().has_layout() {
            let step = self.resize_to_surface(surface);
            if !matches!(step, Step::Continue) {
                return step;
            }
            if !self.tree.borrow().has_layout() {
                debug!("input dropped until the tree is laid out: {input:?}");
                return Step::Continue;
            }
        }
        if self.tree.borrow().focused_platform_view().is_some()
            && !matches!(&input, Input::Key(key) if key.code == KeyCode::Named(NamedKey::Tab))
            && matches!(&input, Input::Key(_) | Input::Ime(_) | Input::Paste(_))
        {
            return Step::Continue;
        }
        match input {
            Input::Key(key) => self.press_key(surface, key),
            Input::Modifiers(modifiers) => {
                self.tree.borrow_mut().set_modifiers(modifiers);
                Step::Continue
            }
            Input::Paste(text) => {
                let events = self.tree.borrow_mut().raw_paste(&text);
                self.dispatch_events(surface, events)
            }
            Input::Ime(ime) => self.ime(surface, ime),
            Input::Moved(x, y) => self.move_pointer(surface, x, y),
            Input::Left => self.leave_pointer(surface),
            Input::Down(x, y) => self.press_pointer(surface, x, y),
            Input::Up(x, y) => self.release_pointer(surface, x, y),
            Input::Wheel(delta) => self.wheel(surface, delta),
            other => self.window_action(surface, other),
        }
    }

    pub(super) fn window_action(&mut self, surface: &dyn Surface, input: Input) -> Step {
        match input {
            Input::Exit => Step::Close,
            Input::Theme(scheme) => self.change_theme(surface, scheme),
            _ => self.resize_to_surface(surface),
        }
    }

    pub(super) fn press_key(&mut self, surface: &dyn Surface, key: KeyPress) -> Step {
        let events = self.tree.borrow_mut().raw_key(key);
        self.dispatch_events(surface, events)
    }

    pub(super) fn ime(&mut self, surface: &dyn Surface, ime: ImeEvent) -> Step {
        let kind = match &ime {
            ImeEvent::Enabled => ImeKind::Enabled,
            ImeEvent::Preedit(text) => ImeKind::Preedit(text.clone()),
            ImeEvent::Commit(text) => ImeKind::Commit(text.clone()),
            ImeEvent::DeleteSurrounding {
                before_bytes,
                after_bytes,
            } => ImeKind::DeleteSurrounding {
                before_bytes: *before_bytes,
                after_bytes: *after_bytes,
            },
            ImeEvent::Disabled => ImeKind::Disabled,
        };
        let events = self.tree.borrow_mut().raw_ime(kind);
        self.dispatch_events(surface, events)
    }

    pub(super) fn sync_ime(&mut self, window: &dyn Window) {
        let area = self.tree.borrow().caret_area();
        if self.ime_area == area {
            return;
        }
        self.ime_area = area;
        let request = match area {
            Some(area) => {
                let data = ImeRequestData::default().with_cursor_area(
                    PhysicalPosition::new(area.x, area.y).into(),
                    PhysicalSize::new(area.width, area.height).into(),
                );
                if self.ime_enabled {
                    ImeRequest::Update(data)
                } else {
                    let capabilities = ImeCapabilities::new().with_cursor_area();
                    match ImeEnableRequest::new(capabilities, data) {
                        Some(enable) => ImeRequest::Enable(enable),
                        None => return,
                    }
                }
            }
            None => {
                if !self.ime_enabled {
                    return;
                }
                ImeRequest::Disable
            }
        };
        match window.request_ime_update(request) {
            Ok(()) => self.ime_enabled = area.is_some(),
            Err(error) => debug!("ime request failed: {error}"),
        }
    }

    pub(super) fn move_pointer(&mut self, surface: &dyn Surface, x: f64, y: f64) -> Step {
        let step = {
            let (px, py) = point(x, y);
            self.cursor = (px, py);
            let events = self.tree.borrow_mut().pointer_raw_moved(px, py);
            self.dispatch(surface, events)
        };
        if step == Step::Continue
            && let Some(drag) = self.drag.as_mut()
        {
            drag.update(surface, x, y);
        }
        step
    }

    pub(super) fn wheel(&mut self, surface: &dyn Surface, delta: WheelDelta) -> Step {
        let offset = delta.logical_offset(surface.scale_factor());
        if !offset.is_finite() {
            return Step::Continue;
        }
        let (x, y) = self.cursor;
        let dy = offset.round() as i32;
        let events = self.tree.borrow_mut().raw_wheel(x, y, dy);
        self.dispatch_events(surface, events)
    }

    pub(super) fn leave_pointer(&mut self, surface: &dyn Surface) -> Step {
        let events = self.tree.borrow_mut().pointer_raw_leave();
        self.dispatch_events(surface, events)
    }

    pub(super) fn press_pointer(&mut self, surface: &dyn Surface, x: f64, y: f64) -> Step {
        let (x, y) = point(x, y);
        self.cursor = (x, y);
        let events = self.tree.borrow_mut().pointer_raw_down(x, y);
        self.dispatch(surface, events)
    }

    pub(super) fn release_pointer(&mut self, surface: &dyn Surface, x: f64, y: f64) -> Step {
        let (x, y) = point(x, y);
        let events = self.tree.borrow_mut().pointer_raw_up(x, y);
        let step = self.dispatch(surface, events);
        self.end_drag(surface);
        step
    }

    pub(super) fn start_drag(&mut self, surface: &dyn Surface) -> Result<(), WindowError> {
        if self.drag.is_some() {
            return Ok(());
        }
        let (x, y) = self.cursor;
        self.drag = Some(DragState::start(surface, f64::from(x), f64::from(y))?);
        Ok(())
    }

    pub(super) fn end_drag(&mut self, surface: &dyn Surface) {
        if self.drag.take().is_some() {
            surface.release_capture();
        }
    }

    pub(super) fn dispatch(
        &mut self,
        surface: &dyn Surface,
        events: Result<Vec<DispatchEvent>, brul_gui::WidgetError>,
    ) -> Step {
        match events {
            Ok(events) => self.dispatch_events(surface, events),
            Err(error) => self.fail(WindowError::Widgets(error).into()),
        }
    }

    pub(super) fn dispatch_events(
        &mut self,
        surface: &dyn Surface,
        events: Vec<DispatchEvent>,
    ) -> Step {
        self.sync_cursor(surface);
        if events.is_empty() {
            return Step::Continue;
        }
        for event in &events {
            let DispatchEvent::Semantic(event) = event else {
                continue;
            };
            let view = match (&event.event, event.target.widget()) {
                (Event::Focus { .. } | Event::Blur { .. }, Some(id)) => {
                    self.tree.borrow().platform_view(id)
                }
                _ => None,
            };
            match (&event.event, view) {
                (Event::Focus { .. }, Some(id)) => {
                    if let Err(error) = self.platform.set_focus(Some(id)) {
                        return self.fail(WindowError::Platform(error).into());
                    }
                }
                (Event::Blur { .. }, Some(_)) => {
                    if let Err(error) = self.platform.set_focus(None) {
                        return self.fail(WindowError::Platform(error).into());
                    }
                }
                _ => {}
            }
        }
        if events.iter().any(|event| {
            matches!(
                event,
                DispatchEvent::Raw(RawUiEvent {
                    event: RawEvent::Drag { .. },
                    ..
                })
            )
        }) && let Err(error) = self.start_drag(surface)
        {
            return self.fail(error.into());
        }
        for event in &events {
            match event {
                DispatchEvent::Semantic(UiEvent {
                    event: Event::Copy { text },
                    ..
                }) => self.clipboard = (!text.is_empty()).then(|| text.clone()),
                DispatchEvent::Raw(RawUiEvent {
                    event: RawEvent::Paste { .. },
                    ..
                }) => self.paste = true,
                _ => {}
            }
        }
        #[cfg(debug_assertions)]
        debug!(
            "widget events: {}",
            debug_events(&self.tree.borrow(), &events)
        );
        #[cfg(not(debug_assertions))]
        debug!("widget events: {events:?}");
        let commands = match (self.handler)(&events) {
            Ok(commands) => commands,
            Err(error) => return self.fail(error),
        };
        debug!("window commands: {commands:?}");
        let step = self.run_commands(surface, &commands);
        self.sync_cursor(surface);
        if self.tree.borrow().snapshot_dirty() {
            self.redraw_pending = true;
        }
        step
    }
}
