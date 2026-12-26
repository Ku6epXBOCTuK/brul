use std::cell::RefCell;
use std::rc::Rc;

use crate::ReactiveHandle;
use crate::graph::Kind;

/// A reactive value cell belonging to one graph.
///
/// ```
/// use brul_reactive::Reactive;
///
/// let reactive = Reactive::new();
/// let graph = reactive.handle();
/// let count = graph.signal(1);
/// assert_eq!(count.get(), 1);
/// count.set(2);
/// assert_eq!(count.get(), 2);
/// ```
pub struct Signal<T> {
    handle: ReactiveHandle,
    id: u32,
    value: Rc<RefCell<T>>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Self {
            handle: self.handle.clone(),
            id: self.id,
            value: Rc::clone(&self.value),
        }
    }
}

impl<T: 'static> Signal<T> {
    pub(crate) fn new(handle: ReactiveHandle, value: T) -> Self {
        let cell = Rc::new(RefCell::new(value));
        let id = handle.graph.create(Kind::Signal, None);
        Self {
            handle,
            id,
            value: cell,
        }
    }
}

impl<T: Clone + 'static> Signal<T> {
    pub fn get(&self) -> T {
        self.handle.graph.track(self.id);
        self.value.borrow().clone()
    }
}

impl<T: Clone + PartialEq + 'static> Signal<T> {
    pub fn set(&self, value: T) {
        let mut current = self.value.borrow_mut();
        if *current == value {
            return;
        }
        *current = value;
        drop(current);
        self.handle.graph.notify(self.id);
    }

    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let mut current = self.value.borrow_mut();
        let before = current.clone();
        f(&mut current);
        if *current == before {
            return;
        }
        drop(current);
        self.handle.graph.notify(self.id);
    }
}
