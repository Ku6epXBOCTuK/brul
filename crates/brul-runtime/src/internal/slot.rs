use std::rc::Rc;

use brul_gui::{Direction, ThemeIndex, Widget};

use super::ComponentHandle;
use super::build::Build;
use super::core::Scope;
use super::error::ViewError;
use super::structure::{Built, View};

pub const DEFAULT_SLOT: &str = "";

pub struct SlotArgument<A = ()> {
    pub name: &'static str,
    pub view: View<A>,
}

impl<A> Clone for SlotArgument<A> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A> Copy for SlotArgument<A> {}

#[derive(Clone)]
pub struct Slots<A = ()> {
    pub component: ComponentHandle,
    pub scope: Scope,
    pub parent: Option<Rc<Slots<A>>>,
    pub(crate) entries: Vec<SlotArgument<A>>,
}

pub fn slot<A>(theme: ThemeIndex, build: &mut Build<A>, name: &str) -> Result<Built, ViewError> {
    let Some(slots) = build.slots() else {
        return Ok(empty_built());
    };
    let Some(argument) = slots.entries.iter().find(|argument| argument.name == name) else {
        return Ok(empty_built());
    };
    let component = Rc::clone(&slots.component);
    let previous_scope = *component.borrow().scope();
    component.borrow_mut().set_scope(slots.scope);
    let previous = build.replace_slots(slots.parent.clone());
    let rendered = (argument.view)(theme, build, &component);
    build.replace_slots(previous);
    component.borrow_mut().set_scope(previous_scope);
    rendered
}

fn empty_built() -> Built {
    Built {
        widget: Widget::view(Direction::Column, Vec::new()),
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    }
}
