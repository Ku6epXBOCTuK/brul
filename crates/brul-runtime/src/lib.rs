mod binding;
mod build;
#[path = "internal/capability.rs"]
mod capability;
mod capability_context;
#[path = "internal/clipboard.rs"]
mod clipboard;
mod component;
mod core;
#[path = "internal/error.rs"]
mod error;
mod event;
#[path = "internal/event_sink.rs"]
mod event_sink;
mod hooks;
mod paint;
#[path = "internal/slot.rs"]
mod slot;
mod state;
mod structure;

#[cfg(test)]
mod tests;

pub use binding::{
    Binding, BindingTarget, Bindings, ClassResolver, Expression, FlagExpression, ImageExpression,
    NumberExpression, PropBinding, PropExpression, PropValue, TextExpression, Write, evaluate,
    write,
};
pub use brul_event::{Event, EventKind, EventSet, RawEvent, RawEventSet, RawKind};
pub use brul_gui::{
    ClipboardData, DispatchEvent, EditBuffer, EditError, EventTarget, ImeApplyOutcome,
    LineBreakMode, Position, RawUiEvent, UiEvent, apply_ime, normalize_paste,
};
pub use build::{Build, BuildParts, Services};
pub use capability::Capability;
pub use capability_context::CapabilityContext;
pub use clipboard::Clipboard;
pub use component::{Instance, PropArgument, instance};
pub use core::{
    CommandSink, Component, ComponentHandle, CoreError, EventCall, FrameworkCommand, FunctionName,
    Host, HostCommand, Scope, Slot, SlotKind, TimerId, TimerKind, TimerOwner, TimerRequest,
    noop_event,
};
pub use error::ViewError;
pub use event::{EventQueue, Handler, Pending};
pub use event_sink::{EventSink, emit as emit_widget_event};
pub use hooks::{
    Apply, Attachment, AttachmentSets, CleanupHook, Dispatch, Element, EventHook, HookResult,
    Hooks, PainterGuard, Param, RawEventHook, apply as apply_capability,
};
pub use paint::{set_flag, set_offset, set_text, set_texture};
pub use slot::{DEFAULT_SLOT, SlotArgument, Slots, slot};
pub use state::{AttachState, StateId};
pub use structure::{
    Built, Rebuilt, RowInfo, RowKey, Structure, StructureRebuild, StructureValue, View,
    register_structure,
};
