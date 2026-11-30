use std::cell::Cell;
use std::rc::Rc;

use brul_reactive::Reactive;

fn counter() -> (Rc<Cell<u32>>, Rc<dyn Fn()>) {
    let calls = Rc::new(Cell::new(0));
    let bump = Rc::clone(&calls);
    (calls, Rc::new(move || bump.set(bump.get() + 1)))
}

#[test]
fn memo_is_lazy_and_cached() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let (calls, count) = counter();
    let source = graph.signal(2);
    let source_read = source.clone();
    let doubled = graph.memo({
        let count = Rc::clone(&count);
        move || {
            count();
            source_read.get() * 2
        }
    });

    assert_eq!(calls.get(), 0, "creation does not compute");
    assert_eq!(doubled.get(), 4);
    assert_eq!(calls.get(), 1);
    assert_eq!(doubled.get(), 4);
    assert_eq!(calls.get(), 1, "clean memo returns cache");

    source.set(3);
    assert_eq!(calls.get(), 1, "write does not compute");
    assert_eq!(doubled.get(), 6);
    assert_eq!(calls.get(), 2);
}

#[test]
fn chain_recomputes_each_node_once() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let source = graph.signal(1);
    let (inner_calls, inner_count) = counter();
    let (outer_calls, outer_count) = counter();

    let source_for_inner = source.clone();
    let inner = graph.memo(move || {
        inner_count();
        source_for_inner.get() + 1
    });
    let outer = graph.memo(move || {
        outer_count();
        inner.get() * 10
    });

    assert_eq!(outer.get(), 20);
    assert_eq!((inner_calls.get(), outer_calls.get()), (1, 1));

    source.set(2);
    assert_eq!(outer.get(), 30);
    assert_eq!((inner_calls.get(), outer_calls.get()), (2, 2));
}

#[test]
fn dependency_switch_drops_old_source() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let (calls, count) = counter();
    let flag = graph.signal(true);
    let left = graph.signal(1);
    let right = graph.signal(10);
    let flag_read = flag.clone();
    let left_read = left.clone();
    let right_read = right.clone();
    let picked = graph.memo(move || {
        count();
        if flag_read.get() {
            left_read.get()
        } else {
            right_read.get()
        }
    });

    assert_eq!(picked.get(), 1);
    assert_eq!(calls.get(), 1);

    flag.set(false);
    assert_eq!(picked.get(), 10);
    assert_eq!(calls.get(), 2);

    left.set(2);
    assert_eq!(picked.get(), 10);
    assert_eq!(calls.get(), 2, "old dependency no longer wakes memo");

    right.set(11);
    assert_eq!(picked.get(), 11);
    assert_eq!(calls.get(), 3);
}

#[test]
fn repeated_read_subscribes_once() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let (calls, count) = counter();
    let source = graph.signal(1);
    let source_read = source.clone();
    let sum = graph.memo(move || {
        count();
        source_read.get() + source_read.get()
    });

    assert_eq!(sum.get(), 2);
    source.set(2);
    assert_eq!(sum.get(), 4);
    assert_eq!(calls.get(), 2, "repeated read does not duplicate recompute");
}
