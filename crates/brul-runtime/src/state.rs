use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub use brul_gui::StateId;

use super::ComponentHandle;

#[derive(Default)]
pub struct States {
    values: HashMap<(StateId, TypeId), Rc<dyn Any>>,
    owners: HashMap<StateId, ComponentHandle>,
}

impl States {
    pub fn get<T: 'static>(
        &mut self,
        id: StateId,
        owner: &ComponentHandle,
        make: impl FnOnce() -> T,
    ) -> Rc<T> {
        self.owners.insert(id, Rc::clone(owner));
        let value = self
            .values
            .entry((id, TypeId::of::<T>()))
            .or_insert_with(|| Rc::new(make()) as Rc<dyn Any>);
        Rc::clone(value)
            .downcast::<T>()
            .expect("key carries the state type")
    }

    pub fn get_cloned<T: 'static>(&self, id: StateId) -> Option<Rc<T>> {
        self.values.get(&(id, TypeId::of::<T>())).map(|value| {
            Rc::clone(value)
                .downcast::<T>()
                .expect("key carries the state type")
        })
    }

    pub fn owner(&self, id: StateId) -> Option<ComponentHandle> {
        self.owners.get(&id).cloned()
    }

    pub fn remove(&mut self, id: StateId) {
        self.values.retain(|(state, _), _| *state != id);
        self.owners.remove(&id);
    }
}

pub type SharedStates = Rc<RefCell<States>>;
