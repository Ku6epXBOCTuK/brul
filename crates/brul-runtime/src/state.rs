use std::cell::RefCell;

pub use brul_gui::StateId;

pub trait AttachState<T: 'static> {
    fn attach_cell(&self) -> &RefCell<Option<T>>;
}
