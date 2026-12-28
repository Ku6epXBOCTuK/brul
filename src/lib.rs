//! BRUL facade: app startup, window roots and the shared `Handle` context.

extern crate self as brul;

pub mod canvas;
#[cfg(debug_assertions)]
mod capture;
mod each;
mod error;
mod handle;
pub mod policy;

pub use brul_kit as kit;
pub use handle::Message;
include!(concat!(env!("OUT_DIR"), "/lang_builtin_markers.rs"));
pub mod logging;
mod run;
mod ui;

pub use brul_frame as frame;
pub use brul_frame::GpuContext;
pub use brul_gpu::effect;
pub use brul_gui as gui;
pub use brul_gui::{
    ClipboardData, DispatchEvent, EditBuffer, EditError, Event, EventKind, EventSet, EventTarget,
    ImeApplyOutcome, LineBreakMode, Position, RawUiEvent, ThemeChannel, ThemeIndex, ThemeSwitch,
    UiEvent, apply_ime, normalize_paste,
};
pub use brul_macros::{attach, effect, widget};
pub use brul_reactive::{Effect, EffectScope, Reactive, ReactiveHandle, Signal};
pub use brul_runtime::{
    Apply, AttachState, Attachment, AttachmentSets, Binding, BindingTarget, Build, BuildParts,
    Built, Capability, CapabilityContext, ClassResolver, CleanupHook, Clipboard, CommandSink,
    Component, ComponentHandle, CoreError, DEFAULT_SLOT, Dispatch, Element, EventCall, EventQueue,
    EventSink, Expression, FlagExpression, FrameworkCommand, FunctionName, Handler, HookResult,
    Hooks, Host, HostCommand, ImageExpression, Instance, NumberExpression, PainterGuard,
    PropArgument, PropBinding, PropExpression, PropValue, RawEvent, RawEventHook, RawEventSet,
    RawKind, Rebuilt, RowInfo, RowKey, Scope, Services, Slot, SlotArgument, SlotKind, Slots,
    StateId, Structure, TextExpression, TimerId, TimerKind, TimerOwner, TimerRequest, View,
    ViewError, apply_capability, emit_widget_event, instance, noop_event, register_structure, slot,
};
pub use brul_style as style;
pub use brul_syntax::ast;
pub use brul_video as video;
pub use brul_webview as webview;
pub use brul_window::headless;
pub use brul_window::perf;
pub use brul_window::{
    Backend, Background, GpuFrame, RawDraw, UnknownBackend, WindowConfig,
    WindowContent as NativeWindowContent, WindowError, WindowKey, WindowPosition, WindowSettings,
};
pub use each::RowMatcher;
pub use error::RunError;
pub use handle::Handle;
pub use run::{
    Example, ExampleExit, PlatformRunOptions, RawExample, RawHandlers, RawRuntime, RawWindowDef,
    Runtime, StateSeeds, WindowContent, WindowDef, run_generated, run_generated_with,
    run_generated_with_platform, run_raw_with_platform,
};
pub use ui::Ui;
pub use wgpu;

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TestTheme {
    Light,
    Dark,
}

#[cfg(test)]
impl From<TestTheme> for brul_gui::ThemeIndex {
    fn from(theme: TestTheme) -> Self {
        match theme {
            TestTheme::Light => Self::new(0),
            TestTheme::Dark => Self::new(1),
        }
    }
}
