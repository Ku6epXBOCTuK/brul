mod binding;
mod build;
#[path = "internal/capability.rs"]
mod capability;
mod capability_context;
#[path = "internal/clipboard.rs"]
mod clipboard;
mod component;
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
    Binding, BindingTarget, Bindings, ClassTable, Expression, FlagExpression, NumberExpression,
    PropBinding, PropExpression, TextExpression, Write, boolean, evaluate, offset, text, write,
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
pub use component::{ComponentHandle, Context, Instance, PropArgument, accepts_prop, instance};
pub use error::ViewError;
pub use event::{ComponentEvent, EventQueue, Handler, Pending, PendingEvent};
pub use event_sink::{EventSink, emit as emit_widget_event};
pub use hooks::{
    Attachment, CleanupHook, Dispatch, Element, EventHook, Hooks, IntoDispatch, PainterGuard,
    Param, RawEventHook, apply as apply_capability,
};
pub use paint::{TextureCache, Textures, set_flag, set_input, set_offset, set_text, set_texture};
pub use slot::{DEFAULT_SLOT, SlotArgument, Slots, slot};
pub use state::{SharedStates, StateId, States};
pub use structure::{
    Built, Rebuilt, RowInfo, RowKey, Structure, StructureRebuild, StructureValue, View,
    register_structure,
};
