use std::rc::Rc;

use brul_gui::{ThemeIndex, Widget, WidgetId};
use brul_script::{Component, Error as ScriptError, Scope, Value};

use super::ComponentHandle;
use super::binding::{Binding, PropBinding};
use super::build::Build;
use super::error::ViewError;
use super::event::Handler;
use super::slot::Slots;

pub trait StructureValue {
    fn call(&self, component: &mut Component) -> Result<Value, ScriptError>;
}

impl<F, T> StructureValue for F
where
    F: Fn(&mut Component) -> Result<T, ScriptError> + 'static,
    T: Into<Value>,
{
    fn call(&self, component: &mut Component) -> Result<Value, ScriptError> {
        self(component).map(Into::into)
    }
}
pub type Rebuilt = Result<(Built, Vec<RowInfo>), ViewError>;
pub type StructureRebuild = fn(ThemeIndex, &mut Build, &ComponentHandle, &[RowInfo]) -> Rebuilt;

pub type View = fn(ThemeIndex, &mut Build, &ComponentHandle) -> Result<Built, ViewError>;

#[derive(Clone)]
pub struct Structure {
    pub parent: WidgetId,
    pub each: bool,
    pub component: ComponentHandle,
    pub scope: Scope,
    pub slots: Option<Rc<Slots>>,
    pub value: Rc<dyn StructureValue>,
    pub rebuild: StructureRebuild,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RowKey {
    Explicit(Value),
    Index(usize),
}

#[derive(Clone)]
pub struct RowInfo {
    pub key: RowKey,
    pub item: Value,
    pub widget: WidgetId,
    pub component: ComponentHandle,
    pub fresh: Option<usize>,
}

pub struct Built {
    pub widget: Widget,
    pub bindings: Vec<Binding>,
    pub handlers: Vec<Handler>,
    pub props: Vec<PropBinding>,
}

pub fn register_structure(
    build: &mut Build,
    component: &ComponentHandle,
    parent: WidgetId,
    each: bool,
    value: impl StructureValue + 'static,
    rebuild: StructureRebuild,
) {
    build.register(Structure {
        parent,
        each,
        component: Rc::clone(component),
        scope: component.borrow().scope().clone(),
        slots: build.slots(),
        value: Rc::new(value),
        rebuild,
    });
}
