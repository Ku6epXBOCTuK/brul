mod keyboard;
mod pointer;
mod scroll;

use std::cell::RefCell;
use std::rc::Rc;

use crate::AttachState;

pub use brul_kit::{
    __BRUL_ATTACH_CANVAS_EDITOR, __brul_attach_canvas_editor_apply,
    __brul_attach_canvas_editor_cleanup, __brul_attach_canvas_editor_event,
    __brul_attach_canvas_editor_raw_event, CanvasEditor, InputPainter, InputSnapshot, InputState,
    canvas_editor,
};
pub use keyboard::*;
pub use pointer::*;
pub use scroll::*;

#[derive(Default)]
pub struct PolicyStates {
    keyboard: RefCell<Option<KeyboardPolicy>>,
    pointer: RefCell<Option<PointerPolicy>>,
    scroll: RefCell<Option<ScrollPolicy>>,
    canvas_editor: RefCell<Option<CanvasEditor>>,
    video: brul_video::VideoStates,
}

macro_rules! policy_attach {
    ($($ty:ty => $field:ident),+ $(,)?) => {
        impl PolicyStates {
            $(
                pub fn $field(&self) -> &RefCell<Option<$ty>> {
                    &self.$field
                }
            )+
            pub fn video(&self) -> &RefCell<Option<Rc<brul_video::Player>>> {
                self.video.attach_cell()
            }
        }

        $(
            impl AttachState<$ty> for PolicyStates {
                fn attach_cell(&self) -> &RefCell<Option<$ty>> {
                    &self.$field
                }
            }
        )+
    };
}

policy_attach! {
    KeyboardPolicy => keyboard,
    PointerPolicy => pointer,
    ScrollPolicy => scroll,
    CanvasEditor => canvas_editor,
}

impl AttachState<Rc<brul_video::Player>> for PolicyStates {
    fn attach_cell(&self) -> &RefCell<Option<Rc<brul_video::Player>>> {
        self.video.attach_cell()
    }
}

#[macro_export]
macro_rules! impl_policy_attach_state {
    ($app:ty, $field:ident) => {
        impl $crate::AttachState<$crate::policy::KeyboardPolicy> for $app {
            fn attach_cell(&self) -> &::std::cell::RefCell<Option<$crate::policy::KeyboardPolicy>> {
                $crate::policy::PolicyStates::keyboard(&self.$field)
            }
        }
        impl $crate::AttachState<$crate::policy::PointerPolicy> for $app {
            fn attach_cell(&self) -> &::std::cell::RefCell<Option<$crate::policy::PointerPolicy>> {
                $crate::policy::PolicyStates::pointer(&self.$field)
            }
        }
        impl $crate::AttachState<$crate::policy::ScrollPolicy> for $app {
            fn attach_cell(&self) -> &::std::cell::RefCell<Option<$crate::policy::ScrollPolicy>> {
                $crate::policy::PolicyStates::scroll(&self.$field)
            }
        }
        impl $crate::AttachState<$crate::policy::CanvasEditor> for $app {
            fn attach_cell(&self) -> &::std::cell::RefCell<Option<$crate::policy::CanvasEditor>> {
                $crate::policy::PolicyStates::canvas_editor(&self.$field)
            }
        }
        impl $crate::AttachState<::std::rc::Rc<$crate::video::Player>> for $app {
            fn attach_cell(
                &self,
            ) -> &::std::cell::RefCell<Option<::std::rc::Rc<$crate::video::Player>>> {
                $crate::policy::PolicyStates::video(&self.$field)
            }
        }
    };
}

#[cfg(test)]
mod tests;
