use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use crate::scope::ScopeInner;

pub(crate) enum Kind {
    Signal,
    Memo,
    Effect,
}

struct Node {
    kind: Kind,
    subscribers: Vec<u32>,
    subscriber_index: HashMap<u32, usize>,
    dependencies: Vec<u32>,
    dirty: bool,
    queued: bool,
    disposed: bool,
    payload: Option<Rc<dyn Any>>,
}

#[derive(Default)]
struct Arena {
    nodes: Vec<Node>,
    free: Vec<u32>,
    stack: Vec<u32>,
    queue: VecDeque<u32>,
    live: usize,
}

#[derive(Default)]
pub(crate) struct Graph {
    arena: RefCell<Arena>,
    trackers: RefCell<Vec<u32>>,
    untracked: Cell<usize>,
    batch_depth: Cell<usize>,
    scopes: RefCell<Vec<Rc<ScopeInner>>>,
}

impl Graph {
    pub(crate) fn create(&self, kind: Kind, payload: Rc<dyn Any>) -> u32 {
        let mut arena = self.arena.borrow_mut();
        let node = Node {
            kind,
            subscribers: Vec::new(),
            subscriber_index: HashMap::new(),
            dependencies: Vec::new(),
            dirty: false,
            queued: false,
            disposed: false,
            payload: Some(payload),
        };
        arena.live += 1;
        match arena.free.pop() {
            Some(id) => {
                arena.nodes[id as usize] = node;
                id
            }
            None => {
                arena.nodes.push(node);
                (arena.nodes.len() - 1) as u32
            }
        }
    }

    pub(crate) fn live_nodes(&self) -> usize {
        self.arena.borrow().live
    }

    pub(crate) fn payload<T: 'static>(&self, id: u32) -> Rc<T> {
        let any = self.arena.borrow().nodes[id as usize]
            .payload
            .as_ref()
            .map(Rc::clone);
        let any = any.expect("node payload missing");
        match any.downcast::<T>() {
            Ok(value) => value,
            Err(_) => panic!("node payload type"),
        }
    }

    pub(crate) fn track(&self, source: u32) {
        if self.untracked.get() > 0 {
            return;
        }
        let tracker = self.trackers.borrow().last().copied();
        if let Some(tracker) = tracker {
            self.subscribe(source, tracker);
        }
    }

    fn subscribe(&self, source: u32, tracker: u32) {
        let mut arena = self.arena.borrow_mut();
        let node = &mut arena.nodes[source as usize];
        if node.subscriber_index.contains_key(&tracker) {
            return;
        }
        node.subscriber_index
            .insert(tracker, node.subscribers.len());
        node.subscribers.push(tracker);
        arena.nodes[tracker as usize].dependencies.push(source);
    }

    fn remove_subscriber(node: &mut Node, tracker: u32) {
        let Some(at) = node.subscriber_index.remove(&tracker) else {
            return;
        };
        node.subscribers.remove(at);
        for subscriber in &node.subscribers[at..] {
            let index = node
                .subscriber_index
                .get_mut(subscriber)
                .expect("subscriber index stays in sync");
            *index -= 1;
        }
    }

    pub(crate) fn run(&self, graph: &Rc<Graph>, id: u32) {
        if self.disposed(id) {
            return;
        }
        self.clear_dependencies(id);
        self.set_dirty(id, false);
        let callback = self.payload::<RefCell<Box<dyn Fn()>>>(id);
        let callback = callback.borrow();
        with_tracker(graph, id, &**callback);
    }

    pub(crate) fn notify(&self, id: u32) {
        let mut arena = self.arena.borrow_mut();
        arena.stack.clear();
        arena.stack.push(id);
        while let Some(current) = arena.stack.pop() {
            let count = arena.nodes[current as usize].subscribers.len();
            for at in 0..count {
                let subscriber = arena.nodes[current as usize].subscribers[at];
                let node = &mut arena.nodes[subscriber as usize];
                if node.disposed {
                    continue;
                }
                match node.kind {
                    Kind::Effect => {
                        if node.queued {
                            continue;
                        }
                        node.queued = true;
                        node.dirty = true;
                        arena.queue.push_back(subscriber);
                    }
                    Kind::Memo => {
                        if node.dirty {
                            continue;
                        }
                        node.dirty = true;
                        arena.stack.push(subscriber);
                    }
                    Kind::Signal => {}
                }
            }
        }
    }

    pub(crate) fn clear_dependencies(&self, id: u32) {
        let mut arena = self.arena.borrow_mut();
        let mut dependencies = std::mem::take(&mut arena.nodes[id as usize].dependencies);
        for &dependency in &dependencies {
            Self::remove_subscriber(&mut arena.nodes[dependency as usize], id);
        }
        dependencies.clear();
        arena.nodes[id as usize].dependencies = dependencies;
    }

    pub(crate) fn is_effect(&self, id: u32) -> bool {
        matches!(self.arena.borrow().nodes[id as usize].kind, Kind::Effect)
    }

    pub(crate) fn is_dirty(&self, id: u32) -> bool {
        self.arena.borrow().nodes[id as usize].dirty
    }

    pub(crate) fn set_dirty(&self, id: u32, dirty: bool) {
        self.arena.borrow_mut().nodes[id as usize].dirty = dirty;
    }

    pub(crate) fn take_dirty(&self, id: u32) -> bool {
        let mut arena = self.arena.borrow_mut();
        let node = &mut arena.nodes[id as usize];
        std::mem::replace(&mut node.dirty, false)
    }

    pub(crate) fn pop_queued(&self) -> Option<u32> {
        self.arena.borrow_mut().queue.pop_front()
    }

    pub(crate) fn clear_queued(&self, id: u32) {
        self.arena.borrow_mut().nodes[id as usize].queued = false;
    }

    pub(crate) fn disposed(&self, id: u32) -> bool {
        self.arena.borrow().nodes[id as usize].disposed
    }

    pub(crate) fn dispose(&self, id: u32) {
        let mut arena = self.arena.borrow_mut();
        let node = &mut arena.nodes[id as usize];
        if node.disposed {
            return;
        }
        node.disposed = true;
        node.dirty = false;
        node.queued = false;
        node.payload = None;
        node.subscribers.clear();
        node.subscriber_index.clear();
        let dependencies = std::mem::take(&mut node.dependencies);
        for dependency in dependencies {
            Self::remove_subscriber(&mut arena.nodes[dependency as usize], id);
        }
        arena.live -= 1;
        arena.free.push(id);
    }

    pub(crate) fn enter_batch(&self) {
        let depth = self.batch_depth.get();
        self.batch_depth.set(depth + 1);
    }

    pub(crate) fn leave_batch(&self) {
        let depth = self.batch_depth.get();
        self.batch_depth.set(depth - 1);
    }

    pub(crate) fn push_scope(&self, scope: Rc<ScopeInner>) {
        self.scopes.borrow_mut().push(scope);
    }

    pub(crate) fn pop_scope(&self) {
        self.scopes.borrow_mut().pop();
    }

    pub(crate) fn current_scope(&self) -> Option<Rc<ScopeInner>> {
        self.scopes.borrow().last().cloned()
    }
}

pub(crate) fn with_tracker<R>(graph: &Rc<Graph>, id: u32, f: impl FnOnce() -> R) -> R {
    struct Pop(Rc<Graph>);
    impl Drop for Pop {
        fn drop(&mut self) {
            self.0.trackers.borrow_mut().pop();
        }
    }

    graph.trackers.borrow_mut().push(id);
    let _pop = Pop(Rc::clone(graph));
    f()
}

pub(crate) fn untrack<R>(graph: &Rc<Graph>, f: impl FnOnce() -> R) -> R {
    struct Restore(Rc<Graph>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let depth = self.0.untracked.get();
            self.0.untracked.set(depth - 1);
        }
    }

    let depth = graph.untracked.get();
    graph.untracked.set(depth + 1);
    let _restore = Restore(Rc::clone(graph));
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn callback() -> Rc<dyn Any> {
        Rc::new(RefCell::new(Box::new(|| {}) as Box<dyn Fn()>))
    }

    fn slots(graph: &Graph) -> usize {
        graph.arena.borrow().nodes.len()
    }

    #[test]
    fn a_disposed_slot_serves_the_next_node() {
        let graph = Graph::default();
        let base = slots(&graph);
        let first = graph.create(Kind::Effect, callback());
        assert_eq!(slots(&graph), base + 1);
        graph.dispose(first);
        let second = graph.create(Kind::Effect, callback());
        assert_eq!(second, first);
        assert_eq!(slots(&graph), base + 1);
        graph.dispose(second);
    }

    #[test]
    fn cycles_do_not_grow_the_arena() {
        let graph = Graph::default();
        let base = slots(&graph);
        for _ in 0..5 {
            let id = graph.create(Kind::Signal, Rc::new(RefCell::new(0)));
            graph.dispose(id);
        }
        assert_eq!(
            slots(&graph),
            base + 1,
            "slots are reused instead of appended"
        );
    }

    #[test]
    fn subscriber_index_survives_removal_and_resubscription() {
        let graph = Graph::default();
        let source = graph.create(Kind::Signal, Rc::new(RefCell::new(0)));
        let first = graph.create(Kind::Effect, callback());
        let second = graph.create(Kind::Effect, callback());
        let third = graph.create(Kind::Effect, callback());

        graph.subscribe(source, first);
        graph.subscribe(source, second);
        graph.subscribe(source, third);
        graph.subscribe(source, second);

        {
            let arena = graph.arena.borrow();
            let node = &arena.nodes[source as usize];
            assert_eq!(node.subscribers, vec![first, second, third]);
            assert_eq!(node.subscriber_index.get(&first), Some(&0));
            assert_eq!(node.subscriber_index.get(&second), Some(&1));
            assert_eq!(node.subscriber_index.get(&third), Some(&2));
        }

        graph.clear_dependencies(second);

        {
            let arena = graph.arena.borrow();
            let node = &arena.nodes[source as usize];
            assert_eq!(node.subscribers, vec![first, third]);
            assert_eq!(node.subscriber_index.get(&first), Some(&0));
            assert_eq!(node.subscriber_index.get(&third), Some(&1));
            assert!(!node.subscriber_index.contains_key(&second));
        }

        graph.subscribe(source, second);

        {
            let arena = graph.arena.borrow();
            let node = &arena.nodes[source as usize];
            assert_eq!(node.subscribers, vec![first, third, second]);
            assert_eq!(node.subscriber_index.get(&second), Some(&2));
        }
    }

    #[test]
    fn dispose_removes_the_subscriber_index() {
        let graph = Graph::default();
        let source = graph.create(Kind::Signal, Rc::new(RefCell::new(0)));
        let effect = graph.create(Kind::Effect, callback());
        graph.subscribe(source, effect);
        graph.dispose(effect);

        let arena = graph.arena.borrow();
        let node = &arena.nodes[source as usize];
        assert!(node.subscribers.is_empty());
        assert!(node.subscriber_index.is_empty());
    }
}
