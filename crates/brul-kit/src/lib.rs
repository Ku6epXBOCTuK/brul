extern crate self as brul;

mod editor;
mod render;

pub use brul_codegen::runtime::{
    Attachment, Binding, BindingTarget, Build, BuildParts, Built, Capability, CapabilityContext,
    ClassTable, Clipboard, ComponentEvent, ComponentHandle, DEFAULT_SLOT, Dispatch, Element,
    EventQueue, EventSink, FlagExpression, Handler, Hooks, Instance, IntoDispatch,
    NumberExpression, PainterGuard, PropArgument, PropBinding, PropExpression, RawEvent,
    RawEventHook, RawEventSet, RawKind, Rebuilt, RowInfo, RowKey, Services, SharedStates,
    SlotArgument, Slots, StateId, States, Structure, TextExpression, View, ViewError,
    apply_capability, emit_widget_event, instance, register_structure, slot,
};
pub use brul_gui as gui;
pub use brul_gui::{
    ClipboardData, DispatchEvent, EditBuffer, EditError, Event, EventKind, EventSet, EventTarget,
    ImeApplyOutcome, LineBreakMode, Position, RawUiEvent, Theme, UiEvent, UnknownTheme, apply_ime,
    normalize_paste,
};
pub use brul_macros::attach;
pub use brul_reactive::{Effect, EffectScope, Reactive, ReactiveHandle, Signal};
pub use brul_script::{
    Component, Dyn, Error, EventCall, Fields, FunctionName, Host, HostCommand, Items, Object,
    ObjectBuilder, Scope, Script, TimerId, TimerKind, TimerOwner, TimerRequest, Value, VariableId,
    items, noop_event,
};
pub use brul_style as style;
pub use brul_syntax::ast;
pub use brul_syntax::markup::PropType;

pub mod canvas {
    use crate::ast::Position;
    use crate::gui::{CanvasSpec, Widget};
    use crate::{Build, Built, ComponentHandle, ViewError};

    pub fn view(
        _theme: Option<&str>,
        _build: &mut Build,
        component: &ComponentHandle,
    ) -> Result<Built, ViewError> {
        let animated = component
            .borrow_mut()
            .seed::<bool>("animated", Position::default())?;
        let focusable = component
            .borrow_mut()
            .seed::<bool>("focusable", Position::default())?;
        Ok(Built {
            widget: Widget::canvas(CanvasSpec::new().animated(animated)).focusable(focusable),
            bindings: Vec::new(),
            handlers: Vec::new(),
            props: Vec::new(),
        })
    }
}

pub enum Message {
    Set(String, Value),
    Call(String, Vec<Value>),
    Invoke(Box<dyn std::any::Any + Send>),
    Widget {
        state: StateId,
        event: String,
        arguments: Vec<Value>,
    },
}

impl std::fmt::Debug for Message {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Set(name, value) => formatter
                .debug_tuple("Set")
                .field(name)
                .field(value)
                .finish(),
            Self::Call(name, arguments) => formatter
                .debug_tuple("Call")
                .field(name)
                .field(arguments)
                .finish(),
            Self::Invoke(_) => formatter.write_str("Invoke(..)"),
            Self::Widget {
                state,
                event,
                arguments,
            } => formatter
                .debug_struct("Widget")
                .field("state", state)
                .field("event", event)
                .field("arguments", arguments)
                .finish(),
        }
    }
}

pub use editor::*;
pub use render::*;

include!(concat!(env!("OUT_DIR"), "/components.rs"));

pub use button::{button_names, button_script, button_view};
pub use card::{card_names, card_script, card_view};
pub use checkbox::{checkbox_names, checkbox_script, checkbox_view};
pub use dialog::{dialog_names, dialog_script, dialog_view};
pub use input::{text_input_names, text_input_script, text_input_view};
pub use tooltip::{tooltip_names, tooltip_script, tooltip_view};

pub mod kit {
    pub use crate::{
        button_names, button_script, button_view, card_names, card_script, card_view,
        checkbox_names, checkbox_script, checkbox_view, dialog_names, dialog_script, dialog_view,
        text_input_names, text_input_script, text_input_view, tooltip_names, tooltip_script,
        tooltip_view,
    };
}
