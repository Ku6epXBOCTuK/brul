use std::cell::RefCell;
use std::marker::PhantomData;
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
    value: PhantomData<fn() -> T>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Self {
            handle: self.handle.clone(),
            id: self.id,
            value: PhantomData,
        }
    }
}

impl<T: 'static> Signal<T> {
    pub(crate) fn new(handle: ReactiveHandle, value: T) -> Self {
        Self {
            id: handle
                .graph
                .create(Kind::Signal, Rc::new(RefCell::new(value))),
            handle,
            value: PhantomData,
        }
    }
}

impl<T: Clone + 'static> Signal<T> {
    pub fn get(&self) -> T {
        self.handle.graph.track(self.id);
        let cell = self.handle.graph.payload::<RefCell<T>>(self.id);
        cell.borrow().clone()
    }

    pub fn set(&self, value: T) {
        {
            let cell = self.handle.graph.payload::<RefCell<T>>(self.id);
            *cell.borrow_mut() = value;
        }
        self.handle.graph.notify(self.id);
    }

    pub fn update(&self, f: impl FnOnce(&mut T)) {
        {
            let cell = self.handle.graph.payload::<RefCell<T>>(self.id);
            f(&mut cell.borrow_mut());
        }
        self.handle.graph.notify(self.id);
    }
}
