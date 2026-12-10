//! BRUL facade: app startup, window roots and the shared `Handle` context.

extern crate self as brul;

pub mod builtins;
pub mod canvas;
#[cfg(debug_assertions)]
mod capture;
#[cfg(test)]
mod display_tests;
mod each;
mod error;
mod event;
mod handle;
pub mod policy;

pub use brul_kit as kit;
pub use handle::Message;
pub mod logging;
mod run;
mod ui;

pub mod build {
    pub use brul_codegen::build::{Error, app};
}

pub use brul_codegen::runtime::{
    Attachment, Binding, BindingTarget, Build, BuildParts, Built, Capability, CapabilityContext,
    ClassResolver, Clipboard, ComponentEvent, ComponentHandle, DEFAULT_SLOT, Dispatch, Element,
    EventQueue, EventSink, FlagExpression, Handler, HookResult, Hooks, Instance, NumberExpression,
    PainterGuard, PropArgument, PropBinding, PropExpression, RawEvent, RawEventHook, RawEventSet,
    RawKind, Rebuilt, RowInfo, RowKey, Services, SharedStates, SlotArgument, Slots, StateId,
    States, Structure, TextExpression, View, ViewError, apply_capability, emit_widget_event,
    instance, register_structure, slot,
};
pub use brul_gpu::effect;
pub use brul_gui as gui;
pub use brul_gui::{
    ClipboardData, DispatchEvent, EditBuffer, EditError, Event, EventKind, EventSet, EventTarget,
    ImeApplyOutcome, LineBreakMode, Position, RawUiEvent, Theme, ThemeIndex, UiEvent, UnknownTheme,
    apply_ime, normalize_paste,
};
pub use brul_macros::{attach, command, effect, host, widget};
pub use brul_reactive::{Effect, EffectScope, Reactive, ReactiveHandle, Signal};
pub use brul_script::{
    Component, Dyn, Error, EventCall, Fields, FunctionName, Host, HostCommand, Items, Object,
    ObjectBuilder, Scope, Script, TimerId, TimerKind, TimerOwner, TimerRequest, Value, VariableId,
    command_argument, items, noop_event,
};
pub use brul_style as style;
pub use brul_syntax::ast;
pub use brul_syntax::markup::PropType;
pub use brul_video as video;
pub use brul_webview as webview;
pub use brul_window::perf;
pub use brul_window::{
    Backend, Background, UnknownBackend, WindowConfig, WindowKey, WindowPosition, WindowSettings,
};
pub use each::RowMatcher;
pub use error::RunError;
pub use handle::Handle;
pub use run::{
    Example, ExampleExit, ExampleHost, PlatformRunOptions, WindowDef, run_generated,
    run_generated_with, run_generated_with_platform,
};
pub use ui::Ui;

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

#[cfg(test)]
impl Theme for TestTheme {
    fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        match name {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}
