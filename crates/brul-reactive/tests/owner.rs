use std::cell::Cell;
use std::rc::Rc;

use brul_reactive::Reactive;

#[test]
fn separate_owners_isolate_effects() {
    let first = Reactive::new();
    let second = Reactive::new();
    let a = first.handle();
    let b = second.handle();

    let source = a.signal(0);
    let observed = source.clone();
    let runs = Rc::new(Cell::new(0));
    let seen = Rc::clone(&runs);
    let _effect = a.effect(move || {
        observed.get();
        seen.set(seen.get() + 1);
    });
    assert_eq!(runs.get(), 1);

    let unused = b.signal(0);
    unused.set(1);
    second.flush();
    assert_eq!(runs.get(), 1, "another owner must not run this effect");

    source.set(1);
    first.flush();
    assert_eq!(runs.get(), 2);
}
