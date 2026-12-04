mod keyboard;
mod pointer;
mod scroll;

pub use brul_kit::{
    __BRUL_ATTACH_EDITOR, __brul_attach_editor_apply, __brul_attach_editor_cleanup,
    __brul_attach_editor_event, __brul_attach_editor_raw_event, PlainEditor, editor,
};
pub use keyboard::*;
pub use pointer::*;
pub use scroll::*;

#[cfg(test)]
mod tests;
