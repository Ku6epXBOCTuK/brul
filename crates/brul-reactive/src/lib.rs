//! BRUL reactive core: signals, memos and effects.
//!
//! A [`Reactive`] owns the graph. A [`ReactiveHandle`] creates nodes but cannot
//! flush them: only the owner decides when effects run. Nodes are arena indices
//! and hold a handle, so subscriptions are tied to one graph and no state is
//! shared through thread locals.
//!
//! ```
//! use brul_reactive::Reactive;
//!
//! let reactive = Reactive::new();
//! let graph = reactive.handle();
//! let count = graph.signal(1);
//! let count_for_memo = count.clone();
//! let doubled = graph.memo(move || count_for_memo.get() * 2);
//! let seen = std::rc::Rc::new(std::cell::Cell::new(0));
//! let runs = std::rc::Rc::clone(&seen);
//! let _effect = graph.effect(move || runs.set(doubled.get()));
//!
//! assert_eq!(seen.get(), 2);
//! count.set(5);
//! reactive.flush();
//! assert_eq!(seen.get(), 10);
//! ```
//!
//! A handle has no flush method, so code that only creates nodes cannot run
//! effects at an arbitrary point:
//!
//! ```compile_fail
//! use brul_reactive::Reactive;
//!
//! let handle = Reactive::new().handle();
//! handle.flush();
//! ```
use std::rc::Rc;

mod effect;
mod graph;
mod memo;
mod scope;
mod signal;

pub use effect::Effect;
pub use memo::Memo;
pub use scope::EffectScope;
pub use signal::Signal;

/// The only owner of a reactive graph. Effects run when [`flush`](Self::flush)
/// is called; no other type can do it.
pub struct Reactive {
    graph: Rc<graph::Graph>,
}

impl Default for Reactive {
    fn default() -> Self {
        Self::new()
    }
}

impl Reactive {
    pub fn new() -> Self {
        Self {
            graph: Rc::new(graph::Graph::default()),
        }
    }

    /// A cloneable capability for creating signals, memos, effects and scopes.
    ///
    /// ```
    /// use brul_reactive::Reactive;
    ///
    /// let graph = Reactive::new().handle();
    /// let count = graph.signal(0);
    /// assert_eq!(count.get(), 0);
    /// ```
    pub fn handle(&self) -> ReactiveHandle {
        ReactiveHandle {
            graph: Rc::clone(&self.graph),
        }
    }

    /// Runs scheduled effects. A write from an effect schedules another pass of
    /// the same call rather than restarting the current one.
    ///
    /// ```
    /// use brul_reactive::Reactive;
    ///
    /// let reactive = Reactive::new();
    /// let graph = reactive.handle();
    /// let count = graph.signal(0);
    /// let observed = count.clone();
    /// let _effect = graph.effect(move || { observed.get(); });
    /// reactive.flush();
    /// ```
    pub fn flush(&self) {
        effect::flush(&self.graph);
    }

    /// Number of arena nodes that have not been removed, for test diagnostics.
    /// Removed slots stay in the arena, so memory is not tracked by this
    /// counter after [`EffectScope::dispose`].
    pub fn live_nodes(&self) -> usize {
        self.graph.live_nodes()
    }
}

/// Capability for creating reactive nodes. It cannot run effects: that belongs
/// to the [`Reactive`] owner.
#[derive(Clone)]
pub struct ReactiveHandle {
    pub(crate) graph: Rc<graph::Graph>,
}

impl ReactiveHandle {
    pub fn signal<T: 'static>(&self, value: T) -> Signal<T> {
        Signal::new(self.clone(), value)
    }

    pub fn memo<T: Clone + 'static>(&self, compute: impl Fn() -> T + 'static) -> Memo<T> {
        Memo::new(self.clone(), compute)
    }

    pub fn effect(&self, callback: impl Fn() + 'static) -> Effect {
        let callback: Box<dyn Fn()> = Box::new(callback);
        let id = self.graph.create(
            graph::Kind::Effect,
            Rc::new(std::cell::RefCell::new(callback)),
        );
        scope::own(&self.graph, id);
        self.graph.run(&self.graph, id);
        Effect {
            handle: self.clone(),
            id,
        }
    }

    pub fn scope(&self) -> EffectScope {
        EffectScope::new(self.clone())
    }

    /// Collects writes. Effects are run by the owner at the next flush.
    ///
    /// ```
    /// use std::cell::Cell;
    /// use std::rc::Rc;
    ///
    /// use brul_reactive::Reactive;
    ///
    /// let reactive = Reactive::new();
    /// let graph = reactive.handle();
    /// let count = graph.signal(0);
    /// let count_read = count.clone();
    /// let runs = Rc::new(Cell::new(0));
    /// let seen = Rc::clone(&runs);
    /// let _effect = graph.effect(move || {
    ///     count_read.get();
    ///     seen.set(seen.get() + 1);
    /// });
    /// assert_eq!(runs.get(), 1);
    ///
    /// graph.batch(|| {
    ///     count.set(1);
    ///     count.set(2);
    /// });
    /// assert_eq!(runs.get(), 1);
    /// reactive.flush();
    /// assert_eq!(runs.get(), 2);
    /// ```
    pub fn batch<R>(&self, f: impl FnOnce() -> R) -> R {
        struct Depth(Rc<graph::Graph>);
        impl Drop for Depth {
            fn drop(&mut self) {
                self.0.leave_batch();
            }
        }

        self.graph.enter_batch();
        let _depth = Depth(Rc::clone(&self.graph));
        f()
    }

    pub fn untrack<R>(&self, f: impl FnOnce() -> R) -> R {
        graph::untrack(&self.graph, f)
    }
}
