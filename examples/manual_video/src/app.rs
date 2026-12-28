use std::cell::RefCell;

use brul::frame::{GpuContext, VideoFormat, VideoSurface, YuvColor, YuvMatrix, YuvRange};
use brul::gui::{Event, KeyCode, LayoutPatch, NamedKey, RawEvent, RawUiEvent, UiEvent};
use brul::{
    AttachState, CapabilityContext, ComponentHandle, CoreError, Dispatch, HookResult, TimerId,
    ViewError,
};

use crate::scene::{
    Control, SourceMode, focus_from_code, format_from_code, matrix_from_code, range_from_code,
};
use crate::source::{TOTAL_FRAMES, VideoSource, format_timecode};
use crate::view::{
    ID_MODE_LABEL, ID_PLAY_BG, ID_PLAY_LABEL, ID_PROGRESS, ID_STATUS_BG, ID_STATUS_TEXT,
    ID_TIMECODE, ID_TRACK_BG, TRACK_W, TRACK_X, progress_width,
};

const FRAME_WAKE_MS: f64 = 16.0;

pub struct SourceState {
    gpu: GpuContext,
    source: VideoSource,
    timer: Option<TimerId>,
    scrubbing: bool,
    pressed_play: bool,
    hover_play: bool,
    hover_scrubber: bool,
}

pub struct VideoAppState {
    surface: VideoSurface,
    attached: RefCell<Option<SourceState>>,
}

impl Default for VideoAppState {
    fn default() -> Self {
        Self {
            surface: VideoSurface::new((crate::source::FRAME_WIDTH, crate::source::FRAME_HEIGHT))
                .expect("frame size is valid"),
            attached: RefCell::new(None),
        }
    }
}

impl VideoAppState {
    pub fn surface(&self) -> &VideoSurface {
        &self.surface
    }
}

impl AttachState<SourceState> for VideoAppState {
    fn attach_cell(&self) -> &RefCell<Option<SourceState>> {
        &self.attached
    }
}

#[derive(Clone, Copy, Debug)]
struct State {
    format: VideoFormat,
    color: YuvColor,
    fallback: bool,
    running: bool,
    frame: u32,
    focus: Option<Control>,
}

fn read_state(component: &ComponentHandle) -> Result<State, CoreError> {
    let mut component = component.borrow_mut();
    let format = format_from_code(component.slot::<u32>("format", 0)?.get());
    let matrix = matrix_from_code(component.slot::<u32>("matrix", 0)?.get());
    let range = range_from_code(component.slot::<u32>("range", 0)?.get());
    let fallback = component.slot::<bool>("fallback", false)?.get();
    let running = component.slot::<bool>("running", true)?.get();
    let frame = component.slot::<u32>("frame", 0)?.get() % TOTAL_FRAMES;
    let focus = focus_from_code(component.slot::<u32>("focus", 0)?.get());
    Ok(State {
        format,
        color: YuvColor { matrix, range },
        fallback,
        running,
        frame,
        focus,
    })
}

fn format_line(state: State) -> String {
    let format = match state.format {
        VideoFormat::Nv12 => "NV12",
        VideoFormat::I420 => "I420",
    };
    let matrix = match state.color.matrix {
        YuvMatrix::Bt601 => "BT.601",
        YuvMatrix::Bt709 => "BT.709",
    };
    let range = match state.color.range {
        YuvRange::Limited => "LIMITED",
        YuvRange::Full => "FULL",
    };
    format!("{format}  640x360  {matrix}  {range}  -  shader YUV to RGB")
}

fn mode_label(fallback: bool) -> &'static str {
    if fallback {
        SourceMode::Fallback(crate::scene::FallbackReason::NoCodec).label()
    } else {
        SourceMode::Decoder.label()
    }
}

fn status_text(fallback: bool) -> &'static str {
    if fallback {
        "NO CODEC - TEST PATTERN"
    } else {
        "EXTERNAL FRAME OK"
    }
}

fn produce(context: &CapabilityContext<VideoAppState>, frame: u32) {
    let mut attached = context.app().attached.borrow_mut();
    if let Some(state) = attached.as_mut() {
        state.source.produce(&state.gpu, frame);
    }
}

fn set_frame(context: &CapabilityContext<VideoAppState>, frame: u32) -> Result<(), ViewError> {
    let frame = frame % TOTAL_FRAMES;
    context
        .component()
        .borrow_mut()
        .slot::<u32>("frame", 0)?
        .set(frame);
    produce(context, frame);
    sync_ui(context)?;
    Ok(())
}

fn set_focus(
    context: &CapabilityContext<VideoAppState>,
    focus: Option<Control>,
) -> Result<(), ViewError> {
    let code = match focus {
        None => 0,
        Some(Control::RunPause) => 1,
        Some(Control::Scrubber) => 2,
    };
    context
        .component()
        .borrow_mut()
        .slot::<u32>("focus", 0)?
        .set(code);
    sync_ui(context)?;
    Ok(())
}

fn set_running(context: &CapabilityContext<VideoAppState>, running: bool) -> Result<(), ViewError> {
    let mut component = context.component().borrow_mut();
    component.slot::<bool>("running", true)?.set(running);
    drop(component);
    sync_timer(context)?;
    sync_ui(context)?;
    Ok(())
}

fn toggle_run(context: &CapabilityContext<VideoAppState>) -> Result<(), ViewError> {
    let running = read_state(context.component())?.running;
    set_running(context, !running)
}

fn seek_from_point(context: &CapabilityContext<VideoAppState>, x: i32) -> Result<(), ViewError> {
    let fraction = (f64::from(x - TRACK_X) / f64::from(TRACK_W)).clamp(0.0, 1.0);
    let target = (fraction * f64::from(TOTAL_FRAMES - 1)).round() as u32;
    set_frame(context, target)
}

fn sync_timer(context: &CapabilityContext<VideoAppState>) -> Result<(), ViewError> {
    let running = read_state(context.component())?.running;
    let mut attached = context.app().attached.borrow_mut();
    let Some(state) = attached.as_mut() else {
        return Ok(());
    };
    match (running, state.timer) {
        (true, None) => {
            let id = context
                .component()
                .borrow_mut()
                .every(FRAME_WAKE_MS, "tick")?;
            state.timer = Some(id);
        }
        (false, Some(id)) => {
            context.component().borrow_mut().cancel(id)?;
            state.timer = None;
        }
        _ => {}
    }
    Ok(())
}

fn sync_ui(context: &CapabilityContext<VideoAppState>) -> Result<(), ViewError> {
    let state = read_state(context.component())?;
    let (hover_play, hover_scrubber, scrubbing) = {
        let attached = context.app().attached.borrow();
        attached
            .as_ref()
            .map(|item| (item.hover_play, item.hover_scrubber, item.scrubbing))
            .unwrap_or((false, false, false))
    };
    let scrubber_active = hover_scrubber || scrubbing;
    let fraction = f64::from(state.frame + 1) / f64::from(TOTAL_FRAMES);
    let width: LayoutPatch = progress_width(fraction as f32);

    if let Some(element) = context.element_for(crate::view::ID_FOCUS_PLAY) {
        element.set_selected(state.focus == Some(Control::RunPause));
    }
    if let Some(element) = context.element_for(crate::view::ID_PLAY_BG) {
        element.set_hovered(hover_play);
    }
    if let Some(element) = context.element_for(ID_TRACK_BG) {
        element.set_hovered(scrubber_active);
    }
    if let Some(element) = context.element_for(ID_PROGRESS) {
        element.set_hovered(scrubber_active);
        element.set_layout(width);
    }
    if let Some(element) = context.element_for(ID_STATUS_BG) {
        element.set_selected(state.fallback);
    }
    if let Some(element) = context.element_for(ID_MODE_LABEL) {
        element.set_selected(state.fallback);
        element.set_text(mode_label(state.fallback));
    }
    if let Some(element) = context.element_for(ID_STATUS_TEXT) {
        element.set_text(status_text(state.fallback));
    }
    if let Some(element) = context.element_for(ID_PLAY_LABEL) {
        element.set_text(if state.running { "PAUSE" } else { "PLAY" });
    }
    if let Some(element) = context.element_for(ID_TIMECODE) {
        element.set_text(format_timecode(state.frame));
    }
    if let Some(element) = context.element_for(crate::view::ID_FORMAT_LINE) {
        element.set_text(format_line(state));
    }
    let target = match state.focus {
        Some(Control::RunPause) => Some(ID_PLAY_BG),
        Some(Control::Scrubber) => Some(ID_TRACK_BG),
        None => None,
    };
    if context.focused() != target {
        context.focus(target);
    }
    Ok(())
}

pub fn attach(context: &CapabilityContext<VideoAppState>) -> Result<(), ViewError> {
    if context.app().attached.borrow().is_none() {
        let gpu = context.gpu().ok_or(ViewError::UnknownValue {
            target: "gpu",
            value: "external video requires the gpu backend".to_owned(),
        })?;
        let state = read_state(context.component())?;
        let source = VideoSource::new(state.format, state.color, context.app().surface.clone());
        *context.app().attached.borrow_mut() = Some(SourceState {
            gpu,
            source,
            timer: None,
            scrubbing: false,
            pressed_play: false,
            hover_play: false,
            hover_scrubber: false,
        });
        produce(context, state.frame);
    }
    sync_timer(context)?;
    sync_ui(context)?;
    Ok(())
}

pub fn event(context: &CapabilityContext<VideoAppState>, event: &UiEvent) -> HookResult {
    if !matches!(event.event, Event::Timer { .. }) {
        return Ok(Dispatch::CONTINUE);
    }
    let state = read_state(context.component())?;
    if state.running {
        set_frame(context, state.frame + 1)?;
    }
    Ok(Dispatch::handled())
}

fn is_scrubber(id: Option<brul::gui::WidgetId>) -> bool {
    matches!(id, Some(ID_TRACK_BG) | Some(ID_PROGRESS))
}

fn is_play(id: Option<brul::gui::WidgetId>) -> bool {
    matches!(id, Some(ID_PLAY_BG) | Some(ID_PLAY_LABEL))
}

pub fn raw_event(context: &CapabilityContext<VideoAppState>, event: &RawUiEvent) -> HookResult {
    let mut handled = false;
    match &event.event {
        RawEvent::PointerMove { x, y, .. } => {
            let hit = context.hit(*x, *y);
            let mut attached = context.app().attached.borrow_mut();
            if let Some(state) = attached.as_mut() {
                state.hover_play = is_play(hit);
                state.hover_scrubber = is_scrubber(hit);
            }
            handled = true;
        }
        RawEvent::PointerLeave {} | RawEvent::PointerCancel {} => {
            let mut attached = context.app().attached.borrow_mut();
            if let Some(state) = attached.as_mut() {
                state.hover_play = false;
                state.hover_scrubber = false;
                state.pressed_play = false;
                state.scrubbing = false;
            }
            handled = true;
        }
        RawEvent::Press { x, y, .. } => {
            let hit = context.hit(*x, *y);
            let play = is_play(hit);
            let scrubber = is_scrubber(hit);
            {
                let mut attached = context.app().attached.borrow_mut();
                if let Some(state) = attached.as_mut() {
                    state.pressed_play = play;
                    state.scrubbing = scrubber;
                    state.hover_play = play;
                    state.hover_scrubber = scrubber;
                }
            }
            if play {
                set_focus(context, Some(Control::RunPause))?;
            }
            if scrubber {
                set_focus(context, Some(Control::Scrubber))?;
                seek_from_point(context, *x)?;
            }
            handled = play || scrubber;
        }
        RawEvent::Drag { x, .. } => {
            let scrubbing = context
                .app()
                .attached
                .borrow()
                .as_ref()
                .is_some_and(|state| state.scrubbing);
            if scrubbing {
                seek_from_point(context, *x)?;
                handled = true;
            }
        }
        RawEvent::Release { x, y, .. } => {
            let (pressed_play, scrubbing) = {
                let mut attached = context.app().attached.borrow_mut();
                match attached.as_mut() {
                    Some(state) => {
                        let result = (state.pressed_play, state.scrubbing);
                        state.pressed_play = false;
                        state.scrubbing = false;
                        result
                    }
                    None => (false, false),
                }
            };
            let hit = context.hit(*x, *y);
            if scrubbing && is_scrubber(hit) {
                seek_from_point(context, *x)?;
                handled = true;
            } else if pressed_play && is_play(hit) {
                toggle_run(context)?;
                handled = true;
            }
            sync_ui(context)?;
        }
        RawEvent::Key { key, .. } => match &key.code {
            KeyCode::Character(text) if text == " " || text.eq_ignore_ascii_case("Space") => {
                toggle_run(context)?;
                handled = true;
            }
            KeyCode::Named(NamedKey::Enter) => {
                if read_state(context.component())?.focus == Some(Control::RunPause) {
                    toggle_run(context)?;
                    handled = true;
                }
            }
            KeyCode::Named(NamedKey::ArrowLeft) => {
                let frame = read_state(context.component())?.frame;
                set_frame(context, frame.wrapping_sub(1))?;
                handled = true;
            }
            KeyCode::Named(NamedKey::ArrowRight) => {
                let frame = read_state(context.component())?.frame;
                set_frame(context, frame + 1)?;
                handled = true;
            }
            KeyCode::Named(NamedKey::Tab) => {
                let next = match read_state(context.component())?.focus {
                    Some(Control::RunPause) => Some(Control::Scrubber),
                    _ => Some(Control::RunPause),
                };
                set_focus(context, next)?;
                handled = true;
            }
            _ => {}
        },
        _ => {}
    }
    if handled {
        sync_ui(context)?;
        Ok(Dispatch::stop())
    } else {
        Ok(Dispatch::CONTINUE)
    }
}

pub fn cleanup(context: &CapabilityContext<VideoAppState>) {
    let mut attached = context.app().attached.borrow_mut();
    if let Some(state) = attached.take()
        && let Some(timer) = state.timer
    {
        let _ = context.component().borrow_mut().cancel(timer);
    }
}

#[cfg(test)]
mod tests {
    use brul::frame::{YuvColor, YuvMatrix, YuvRange};

    use super::{format_line, mode_label, status_text};
    use crate::scene::{Control, FallbackReason, SourceMode};
    use crate::source::format_timecode;

    #[test]
    fn labels_match_the_video_probe_strings() {
        let state = super::State {
            format: brul::frame::VideoFormat::Nv12,
            color: YuvColor {
                matrix: YuvMatrix::Bt709,
                range: YuvRange::Limited,
            },
            fallback: false,
            running: true,
            frame: 6,
            focus: Some(Control::RunPause),
        };
        assert_eq!(
            format_line(state),
            "NV12  640x360  BT.709  LIMITED  -  shader YUV to RGB"
        );
        assert_eq!(mode_label(false), SourceMode::Decoder.label());
        assert_eq!(
            mode_label(true),
            SourceMode::Fallback(FallbackReason::NoCodec).label()
        );
        assert_eq!(status_text(false), "EXTERNAL FRAME OK");
        assert_eq!(status_text(true), "NO CODEC - TEST PATTERN");
        assert_eq!(format_timecode(6), "00:00.10 / 00:05.00  FRAME 006");
    }
}
