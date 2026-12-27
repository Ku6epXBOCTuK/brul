extern crate self as brul;

mod editor;
mod render;

pub use brul_gui as gui;
pub use brul_gui::{
    ClipboardData, DispatchEvent, EditBuffer, EditError, Event, EventKind, EventSet, EventTarget,
    ImeApplyOutcome, LineBreakMode, Position, RawUiEvent, ThemeChannel, ThemeIndex, ThemeSwitch,
    UiEvent, apply_ime, normalize_paste,
};
pub use brul_macros::attach;
pub use brul_reactive::{Effect, EffectScope, Reactive, ReactiveHandle, Signal};
pub use brul_runtime::{
    Apply, AttachState, Attachment, AttachmentSets, Binding, BindingTarget, Build, BuildParts,
    Built, Capability, CapabilityContext, ClassResolver, CleanupHook, Clipboard, CommandSink,
    Component, ComponentHandle, CoreError, DEFAULT_SLOT, Dispatch, Element, EventCall, EventQueue,
    EventSink, Expression, FlagExpression, FrameworkCommand, FunctionName, Handler, HookResult,
    Hooks, Host, HostCommand, ImageExpression, Instance, NumberExpression, PainterGuard,
    PropArgument, PropBinding, PropExpression, RawEvent, RawEventHook, RawEventSet, RawKind,
    Rebuilt, RowInfo, RowKey, Scope, Services, Slot, SlotArgument, SlotKind, Slots, StateId,
    Structure, TextExpression, TimerId, TimerKind, TimerOwner, TimerRequest, View, ViewError,
    apply_capability, emit_widget_event, instance, noop_event, register_structure, slot,
};
pub use brul_style as style;
pub use brul_syntax::ast;

pub mod canvas {
    use crate::gui::{CanvasSpec, Widget};
    use crate::{Build, Built, ComponentHandle, ViewError};

    pub fn view(
        _theme: Option<&str>,
        _build: &mut Build,
        component: &ComponentHandle,
    ) -> Result<Built, ViewError> {
        let animated = component
            .borrow_mut()
            .slot::<bool>("animated", false)?
            .get();
        let focusable = component
            .borrow_mut()
            .slot::<bool>("focusable", false)?
            .get();
        Ok(Built {
            widget: Widget::canvas(CanvasSpec::new().animated(animated)).focusable(focusable),
            bindings: Vec::new(),
            handlers: Vec::new(),
            props: Vec::new(),
        })
    }
}

pub use editor::*;
pub use render::*;
