use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use brul_event::EventKind;
use brul_gui::{RawUiEvent, UiEvent, WidgetId};
use brul_script::{Dyn, Error as ScriptError, EventCall, Host, Value};
use brul_syntax::markup::PropType;

use super::ComponentHandle;
use super::component::accepts_prop;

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

pub struct ComponentEvent {
    pub name: &'static str,
    pub call: Rc<dyn EventCall>,
    pub params: &'static [PropType],
    pub component: ComponentHandle,
}

pub struct PendingEvent {
    pub component: ComponentHandle,
    pub call: Rc<dyn EventCall>,
    pub arguments: Vec<Dyn>,
}

pub enum Pending {
    Component(PendingEvent),
    Ui(UiEvent),
    Raw(RawUiEvent),
}

impl From<PendingEvent> for Pending {
    fn from(event: PendingEvent) -> Self {
        Self::Component(event)
    }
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

    pub(crate) fn weak(&self) -> WeakEventQueue {
        WeakEventQueue(Rc::downgrade(&self.0))
    }
}

#[derive(Clone)]
pub(crate) struct WeakEventQueue(Weak<RefCell<VecDeque<Pending>>>);

impl WeakEventQueue {
    fn push(&self, event: impl Into<Pending>) {
        if let Some(queue) = self.0.upgrade() {
            queue.borrow_mut().push_back(event.into());
        }
    }
}

pub(crate) struct EventHost {
    pub(crate) events: Vec<ComponentEvent>,
    pub(crate) queue: WeakEventQueue,
}

impl Host for EventHost {
    fn call(&mut self, name: &str, arguments: &[Value]) -> Result<Value, ScriptError> {
        let Some(event) = self.events.iter().find(|event| event.name == name) else {
            return Err(ScriptError::UnknownFunction(name.to_owned()));
        };
        if event.params.len() != arguments.len() {
            return Err(ScriptError::FunctionArity {
                name: event.name.to_owned(),
                expected: event.params.len(),
                found: arguments.len(),
            });
        }
        for (ty, value) in event.params.iter().zip(arguments) {
            if !accepts_prop(value, ty) {
                return Err(ScriptError::event_argument(
                    event.name.to_owned(),
                    ty,
                    value,
                ));
            }
        }
        self.queue.push(PendingEvent {
            component: Rc::clone(&event.component),
            call: Rc::clone(&event.call),
            arguments: arguments.iter().cloned().map(Dyn::from).collect(),
        });
        Ok(Value::Null)
    }
}
