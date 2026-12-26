use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use brul_event::EventKind;
use brul_gui::{RawUiEvent, UiEvent, WidgetId};

use super::ComponentHandle;
use super::core::EventCall;

#[derive(Clone)]
pub struct Handler {
    pub widget: Option<WidgetId>,
    pub event: EventKind,
    pub call: Rc<dyn EventCall>,
    pub component: ComponentHandle,
}

impl Handler {
    pub fn new(
        component: &ComponentHandle,
        widget: Option<WidgetId>,
        event: EventKind,
        call: impl EventCall + 'static,
    ) -> Self {
        Self {
            widget,
            event,
            call: Rc::new(call),
            component: Rc::clone(component),
        }
    }
}

pub enum Pending {
    Ui(UiEvent),
    Raw(RawUiEvent),
}

impl From<UiEvent> for Pending {
    fn from(event: UiEvent) -> Self {
        Self::Ui(event)
    }
}

impl From<RawUiEvent> for Pending {
    fn from(event: RawUiEvent) -> Self {
        Self::Raw(event)
    }
}

#[derive(Clone, Default)]
pub struct EventQueue(Rc<RefCell<VecDeque<Pending>>>);

impl EventQueue {
    pub fn push(&self, event: impl Into<Pending>) {
        self.0.borrow_mut().push_back(event.into());
    }

    pub fn take(&self) -> Option<Pending> {
        self.0.borrow_mut().pop_front()
    }
}
