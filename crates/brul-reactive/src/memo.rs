use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use crate::ReactiveHandle;
use crate::graph::{self, Kind};

/// A derived value belonging to one graph, computed lazily and cached between
/// passes.
///
/// ```
/// use brul_reactive::Reactive;
///
/// let reactive = Reactive::new();
/// let graph = reactive.handle();
/// let count = graph.signal(1);
/// let source = count.clone();
/// let doubled = graph.memo(move || source.get() * 2);
/// assert_eq!(doubled.get(), 2);
/// ```
pub struct Memo<T> {
    handle: ReactiveHandle,
    id: u32,
    value: PhantomData<fn() -> T>,
}

impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        Self {
            handle: self.handle.clone(),
            id: self.id,
            value: PhantomData,
        }
    }
}

struct MemoCell<T> {
    compute: RefCell<Box<dyn Fn() -> T>>,
    value: RefCell<Option<T>>,
}

impl<T: Clone + 'static> Memo<T> {
    pub(crate) fn new(handle: ReactiveHandle, compute: impl Fn() -> T + 'static) -> Self {
        let memo = Self {
            id: handle.graph.create(
                Kind::Memo,
                Rc::new(MemoCell {
                    compute: RefCell::new(Box::new(compute)),
                    value: RefCell::new(None),
                }),
            ),
            handle,
            value: PhantomData,
        };
        memo.handle.graph.set_dirty(memo.id, true);
        memo
    }

    pub fn get(&self) -> T {
        self.refresh();
        let cell = self.handle.graph.payload::<MemoCell<T>>(self.id);
        cell.value
            .borrow()
            .clone()
            .expect("memo computed after refresh")
    }

    fn refresh(&self) {
        self.handle.graph.track(self.id);
        if !self.handle.graph.is_dirty(self.id) {
            return;
        }
        self.handle.graph.clear_dependencies(self.id);
        let cell = self.handle.graph.payload::<MemoCell<T>>(self.id);
        let value = {
            let compute = cell.compute.borrow();
            graph::with_tracker(&self.handle.graph, self.id, &**compute)
        };
        *cell.value.borrow_mut() = Some(value);
        self.handle.graph.set_dirty(self.id, false);
    }
}
