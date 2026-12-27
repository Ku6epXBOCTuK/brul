use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use brul_gui::{ThemeIndex, Widget, WidgetId};

use super::ComponentHandle;
use super::binding::{Binding, PropBinding};
use super::build::Build;
use super::core::{Component, CoreError, Scope};
use super::error::ViewError;
use super::event::Handler;
use super::slot::Slots;

pub trait StructureValue {
    fn call(&self, component: &mut Component) -> Result<u64, CoreError>;
}

impl<F, T> StructureValue for F
where
    F: Fn(&mut Component) -> Result<T, CoreError>,
    T: Hash,
{
    fn call(&self, component: &mut Component) -> Result<u64, CoreError> {
        let value = self(component)?;
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        Ok(hasher.finish())
    }
}

pub type Rebuilt = Result<(Built, Vec<RowInfo>), ViewError>;
pub type StructureRebuild<A = ()> =
    fn(ThemeIndex, &mut Build<A>, &ComponentHandle, &[RowInfo]) -> Rebuilt;
pub type View<A = ()> = fn(ThemeIndex, &mut Build<A>, &ComponentHandle) -> Result<Built, ViewError>;

pub struct Structure<A = ()> {
    pub parent: WidgetId,
    pub each: bool,
    pub component: ComponentHandle,
    pub scope: Scope,
    pub slots: Option<Rc<Slots<A>>>,
    pub value: Rc<dyn StructureValue>,
    pub rebuild: StructureRebuild<A>,
}

impl<A> Clone for Structure<A> {
    fn clone(&self) -> Self {
        Self {
            parent: self.parent,
            each: self.each,
            component: Rc::clone(&self.component),
            scope: self.scope,
            slots: self.slots.clone(),
            value: Rc::clone(&self.value),
            rebuild: self.rebuild,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RowKey {
    Explicit(u64),
    Index(usize),
}

#[derive(Clone)]
pub struct RowInfo {
    pub key: RowKey,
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

pub fn register_structure<A>(
    build: &mut Build<A>,
    component: &ComponentHandle,
    parent: WidgetId,
    each: bool,
    value: impl StructureValue + 'static,
    rebuild: StructureRebuild<A>,
) {
    build.register(Structure {
        parent,
        each,
        component: Rc::clone(component),
        scope: *component.borrow().scope(),
        slots: build.slots(),
        value: Rc::new(value),
        rebuild,
    });
}
