use std::cell::{Cell, RefCell};
use std::rc::Rc;

use brul_reactive::Reactive;

fn counter() -> (Rc<Cell<u32>>, Rc<dyn Fn()>) {
    let calls = Rc::new(Cell::new(0));
    let bump = Rc::clone(&calls);
    (calls, Rc::new(move || bump.set(bump.get() + 1)))
}

#[test]
fn child_effects_stop_with_parent() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let parent = graph.scope();
    let child = parent.child();
    let source = graph.signal(0);
    let (runs, count) = counter();
    let reader = source.clone();
    let child_graph = graph.clone();
    child.run(move || {
        child_graph.effect(move || {
            reader.get();
            count();
        });
    });

    assert_eq!(runs.get(), 1);
    parent.dispose();
    source.set(1);
    reactive.flush();
    assert_eq!(runs.get(), 1, "child effect is stopped by parent");
}

#[test]
fn cleanups_run_once_on_dispose_and_drop() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let scope = graph.scope();
    let calls = Rc::new(Cell::new(0));
    let bump = Rc::clone(&calls);
    scope.on_cleanup(move || bump.set(bump.get() + 1));

    scope.dispose();
    scope.dispose();
    drop(scope);
    assert_eq!(calls.get(), 1);
}

#[test]
fn cleanup_registered_after_dispose_runs_immediately() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let scope = graph.scope();
    scope.dispose();
    let calls = Rc::new(Cell::new(0));
    let bump = Rc::clone(&calls);
    scope.on_cleanup(move || bump.set(bump.get() + 1));
    assert_eq!(calls.get(), 1);
}

#[test]
fn child_drop_stops_its_effects() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let parent = graph.scope();
    let source = graph.signal(0);
    let (runs, count) = counter();
    {
        let child = parent.child();
        let reader = source.clone();
        let child_graph = graph.clone();
        child.run(move || {
            child_graph.effect(move || {
                reader.get();
                count();
            });
        });
    }

    source.set(1);
    reactive.flush();
    assert_eq!(runs.get(), 1, "dropped child stops its effect");
}

#[test]
fn cleanups_run_in_reverse_order() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let scope = graph.scope();
    let log = Rc::new(RefCell::new(Vec::new()));
    for step in ["first", "second"] {
        let log = Rc::clone(&log);
        scope.on_cleanup(move || log.borrow_mut().push(step));
    }

    scope.dispose();
    assert_eq!(*log.borrow(), vec!["second", "first"]);
}

#[test]
fn nested_children_stop_with_root() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let root = graph.scope();
    let middle = root.child();
    let leaf = middle.child();
    let calls = Rc::new(Cell::new(0));
    let bump = Rc::clone(&calls);
    leaf.on_cleanup(move || bump.set(bump.get() + 1));

    root.dispose();
    assert_eq!(calls.get(), 1);
}

#[test]
fn child_of_disposed_scope_runs_no_effects() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let parent = graph.scope();
    parent.dispose();
    let child = parent.child();
    let (runs, count) = counter();
    child.run(move || {
        graph.effect(move || count());
    });

    assert_eq!(runs.get(), 0, "effect is disposed before its first run");
}
