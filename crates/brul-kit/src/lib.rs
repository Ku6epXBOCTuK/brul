extern crate self as brul;

mod editor;

pub use brul_codegen::runtime::{
    Attachment, CapabilityContext, Dispatch, IntoDispatch, RawEvent, RawEventSet, ViewError,
};
pub use brul_gui as gui;
pub use brul_gui::{EditBuffer, Event, EventKind, EventSet, RawKind, RawUiEvent, UiEvent};
pub use brul_macros::attach;
pub use brul_script::Dyn;

pub use editor::*;
