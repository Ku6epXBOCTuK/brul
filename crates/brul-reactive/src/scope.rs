use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::ReactiveHandle;
use crate::graph::Graph;

/// Owner of cleanups in one graph: effects, child scopes and [`on_cleanup`](Self::on_cleanup)
/// closures are stopped by [`dispose`](Self::dispose), on drop and with the parent.
///
/// ```
/// use std::cell::Cell;
/// use std::rc::Rc;
///
/// use brul_reactive::Reactive;
///
/// let reactive = Reactive::new();
/// let graph = reactive.handle();
/// let scope = graph.scope();
/// let count = graph.signal(0);
/// let count_read = count.clone();
/// let runs = Rc::new(Cell::new(0));
/// let cleanups = Rc::new(Cell::new(0));
/// let stopped = Rc::clone(&cleanups);
/// scope.on_cleanup(move || stopped.set(stopped.get() + 1));
/// scope.run({
///     let runs = Rc::clone(&runs);
///     move || {
///         graph.effect(move || {
///             count_read.get();
///             runs.set(runs.get() + 1);
///         });
///     }
/// });
/// assert_eq!(runs.get(), 1);
///
/// count.set(1);
/// reactive.flush();
/// assert_eq!(runs.get(), 2);
///
/// scope.dispose();
/// scope.dispose();
/// count.set(2);
/// reactive.flush();
/// assert_eq!(runs.get(), 2);
/// assert_eq!(cleanups.get(), 1);
/// ```
pub struct EffectScope {
    inner: Rc<ScopeInner>,
}

pub(crate) struct ScopeInner {
    graph: Rc<Graph>,
    effects: RefCell<Vec<u32>>,
    children: RefCell<Vec<Rc<ScopeInner>>>,
    cleanups: RefCell<Vec<Box<dyn FnOnce()>>>,
    disposed: Cell<bool>,
}

impl ScopeInner {
    fn new(graph: Rc<Graph>) -> Self {
        Self {
            graph,
            effects: RefCell::new(Vec::new()),
            children: RefCell::new(Vec::new()),
            cleanups: RefCell::new(Vec::new()),
            disposed: Cell::new(false),
        }
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        let effects: Vec<_> = self.effects.borrow_mut().drain(..).collect();
        for effect in effects {
            self.graph.dispose(effect);
        }
        let children: Vec<_> = self.children.borrow_mut().drain(..).collect();
        for child in children {
            child.dispose();
        }
        let cleanups: Vec<_> = self.cleanups.borrow_mut().drain(..).collect();
        for cleanup in cleanups.into_iter().rev() {
            cleanup();
        }
    }
}

impl EffectScope {
    pub(crate) fn new(handle: ReactiveHandle) -> Self {
        Self {
            inner: Rc::new(ScopeInner::new(handle.graph)),
        }
    }

    /// Runs `f`, binding effects it creates to this scope.
    pub fn run<R>(&self, f: impl FnOnce() -> R) -> R {
        struct Pop(Rc<Graph>);
        impl Drop for Pop {
            fn drop(&mut self) {
                self.0.pop_scope();
            }
        }

        self.inner.graph.push_scope(Rc::clone(&self.inner));
        let _pop = Pop(Rc::clone(&self.inner.graph));
        f()
    }

    /// Creates a child scope; its cleanups run with this `EffectScope`.
    pub fn child(&self) -> Self {
        let child = Self {
            inner: Rc::new(ScopeInner::new(Rc::clone(&self.inner.graph))),
        };
        if self.inner.disposed.get() {
            child.inner.dispose();
        } else {
            self.inner
                .children
                .borrow_mut()
                .push(Rc::clone(&child.inner));
        }
        child
    }

    /// Registers a `cleanup` for a timer, subscription or other resource.
    /// Closures run in reverse registration order; on a disposed scope they
    /// run immediately.
    pub fn on_cleanup(&self, cleanup: impl FnOnce() + 'static) {
        if self.inner.disposed.get() {
            cleanup();
        } else {
            self.inner.cleanups.borrow_mut().push(Box::new(cleanup));
        }
    }

    /// Stops this scope's and its children's effects, then runs cleanups.
    /// Repeated calls and a later drop of the `EffectScope` do nothing.
    pub fn dispose(&self) {
        self.inner.dispose();
    }
}

impl Drop for EffectScope {
    fn drop(&mut self) {
        self.inner.dispose();
    }
}

pub(crate) fn own(graph: &Rc<Graph>, id: u32) {
    if let Some(scope) = graph.current_scope() {
        if scope.disposed.get() {
            graph.dispose(id);
        } else {
            scope.effects.borrow_mut().push(id);
        }
    }
}
