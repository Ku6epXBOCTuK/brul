use std::rc::Rc;

use crate::ReactiveHandle;
use crate::graph::Graph;

/// A side effect belonging to one graph. It runs on creation and after every
/// write to a signal it read, at the owner's next flush.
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
#[derive(Clone)]
pub struct Effect {
    pub(crate) handle: ReactiveHandle,
    pub(crate) id: u32,
}

impl Effect {
    pub fn dispose(&self) {
        self.handle.graph.dispose(self.id);
    }
}

pub(crate) fn flush(graph: &Rc<Graph>) {
    while let Some(id) = graph.pop_queued() {
        graph.clear_queued(id);
        if graph.disposed(id) {
            continue;
        }
        // NOTE: a queue entry outlives its effect, and a reused slot may hold
        // a signal or memo now
        if !graph.is_effect(id) {
            continue;
        }
        if graph.take_dirty(id) {
            graph.run(graph, id);
        }
    }
}
