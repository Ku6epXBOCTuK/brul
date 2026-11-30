use std::cell::{Cell, RefCell};
use std::rc::Rc;

use brul_reactive::Reactive;

fn counter() -> (Rc<Cell<u32>>, Rc<dyn Fn()>) {
    let calls = Rc::new(Cell::new(0));
    let bump = Rc::clone(&calls);
    (calls, Rc::new(move || bump.set(bump.get() + 1)))
}

#[test]
fn effect_runs_at_creation_and_waits_for_flush() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let source = graph.signal(1);
    let (runs, count) = counter();
    let reader = source.clone();
    let _effect = graph.effect(move || {
        reader.get();
        count();
    });

    assert_eq!(runs.get(), 1, "effect runs on creation");
    source.set(2);
    assert_eq!(runs.get(), 1, "write only schedules");
    reactive.flush();
    assert_eq!(runs.get(), 2);
    reactive.flush();
    assert_eq!(runs.get(), 2, "clean effect does not rerun");
}

#[test]
fn batch_runs_effects_once_at_the_end() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let source = graph.signal(0);
    let (runs, count) = counter();
    let reader = source.clone();
    let _effect = graph.effect(move || {
        reader.get();
        count();
    });

    graph.batch(|| {
        source.set(1);
        source.set(2);
        assert_eq!(runs.get(), 1, "effects wait for the batch");
    });
    reactive.flush();
    assert_eq!(runs.get(), 2);

    graph.batch(|| {
        source.set(3);
        graph.batch(|| source.set(4));
        assert_eq!(runs.get(), 2, "inner batch waits for the outer one");
    });
    reactive.flush();
    assert_eq!(runs.get(), 3);
}

#[test]
fn untrack_reads_without_subscribing() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let tracked = graph.signal(0);
    let hidden = graph.signal(0);
    let (runs, count) = counter();
    let tracked_read = tracked.clone();
    let hidden_read = hidden.clone();
    let effect_graph = graph.clone();
    let untrack_graph = graph.clone();
    let _effect = effect_graph.effect(move || {
        tracked_read.get();
        untrack_graph.untrack(|| hidden_read.get());
        count();
    });

    hidden.set(1);
    reactive.flush();
    assert_eq!(runs.get(), 1, "untracked read does not subscribe");

    tracked.set(1);
    reactive.flush();
    assert_eq!(runs.get(), 2);
}

#[test]
fn scope_dispose_stops_effects_and_subscriptions() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let scope = graph.scope();
    let source = graph.signal(0);
    let (runs, count) = counter();
    let reader = source.clone();
    let scope_graph = graph.clone();
    scope.run(move || {
        scope_graph.effect(move || {
            reader.get();
            count();
        });
    });

    assert_eq!(runs.get(), 1);
    source.set(1);
    reactive.flush();
    assert_eq!(runs.get(), 2);

    scope.dispose();
    source.set(2);
    reactive.flush();
    assert_eq!(runs.get(), 2, "disposed effect ignores writes");
}

#[test]
fn effect_follows_memo_chain() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let source = graph.signal(1);
    let source_for_memo = source.clone();
    let doubled = graph.memo(move || source_for_memo.get() * 2);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    let _effect = graph.effect(move || log.borrow_mut().push(doubled.get()));

    assert_eq!(*seen.borrow(), vec![2]);
    source.set(3);
    reactive.flush();
    assert_eq!(*seen.borrow(), vec![2, 6]);
}

#[test]
fn effect_write_schedules_second_pass() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let source = graph.signal(0);
    let mirror = graph.signal(0);
    let (runs, count) = counter();
    let source_read = source.clone();
    let mirror_io = mirror.clone();
    let _effect = graph.effect(move || {
        let value = source_read.get();
        count();
        if mirror_io.get() != value {
            mirror_io.set(value);
        }
    });

    assert_eq!(runs.get(), 1);
    source.set(2);
    reactive.flush();
    assert_eq!(mirror.get(), 2);
    assert_eq!(runs.get(), 3, "write inside effect schedules one more pass");
}

#[test]
fn effect_drops_stale_dependencies() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let flag = graph.signal(true);
    let left = graph.signal(1);
    let right = graph.signal(10);
    let (runs, count) = counter();
    let flag_read = flag.clone();
    let left_read = left.clone();
    let right_read = right.clone();
    let _effect = graph.effect(move || {
        if flag_read.get() {
            left_read.get()
        } else {
            right_read.get()
        };
        count();
    });

    assert_eq!(runs.get(), 1);
    flag.set(false);
    reactive.flush();
    assert_eq!(runs.get(), 2);

    left.set(2);
    reactive.flush();
    assert_eq!(runs.get(), 2, "old dependency does not wake effect");

    right.set(11);
    reactive.flush();
    assert_eq!(runs.get(), 3);
}

#[test]
fn a_reused_slot_does_not_run_a_memo_from_the_queue() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let scope = graph.scope();
    let source = graph.signal(0);
    let (runs, count) = counter();
    let reader = source.clone();
    let scope_graph = graph.clone();
    scope.run(move || {
        scope_graph.effect(move || {
            reader.get();
            count();
        });
    });

    source.set(1);
    scope.dispose();
    let memo = graph.memo(|| 7);
    reactive.flush();

    assert_eq!(runs.get(), 1, "the disposed effect stays stopped");
    assert_eq!(memo.get(), 7);
}
