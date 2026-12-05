extern crate self as brul;

mod editor;
mod render;

pub use brul_codegen::runtime::{
    Attachment, CapabilityContext, Dispatch, IntoDispatch, PainterGuard, RawEvent, RawEventSet,
    ViewError,
};
pub use brul_gui as gui;
pub use brul_gui::{EditBuffer, Event, EventKind, EventSet, RawKind, RawUiEvent, UiEvent};
pub use brul_macros::attach;
pub use brul_script::{Dyn, Object, Value};

pub use editor::*;
pub use render::*;
