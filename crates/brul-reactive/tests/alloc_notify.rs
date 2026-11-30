use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use brul_reactive::Reactive;

struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn allocations() -> usize {
    ALLOCATIONS.load(Ordering::Relaxed)
}

#[test]
fn a_bump_allocates_nothing_once_the_buffers_are_warm() {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let plain = graph.signal(0_u32);
    plain.set(1);
    let before = allocations();
    for value in 0..1000 {
        plain.set(value);
    }
    assert_eq!(allocations() - before, 0, "bump without subscribers");

    let signal = graph.signal(0_u32);
    let signal_read = signal.clone();
    let doubled = graph.memo(move || signal_read.get() * 2);
    assert_eq!(doubled.get(), 0);
    signal.set(1);
    assert_eq!(doubled.get(), 2);
    let before = allocations();
    for value in 0..1000 {
        signal.set(value);
    }
    assert_eq!(allocations() - before, 0, "bump with a memo");
    assert_eq!(doubled.get(), 1998);

    let scope = graph.scope();
    let watched = graph.signal(0_u32);
    let watched_read = watched.clone();
    let effect_graph = graph.clone();
    let seen = Rc::new(Cell::new(0_u32));
    {
        let seen = Rc::clone(&seen);
        scope.run(move || {
            effect_graph.effect(move || {
                seen.set(watched_read.get());
            });
        });
    }
    watched.set(1);
    reactive.flush();
    let before = allocations();
    for value in 0..1000 {
        watched.set(value);
        reactive.flush();
    }
    assert_eq!(allocations() - before, 0, "effect run");
    assert_eq!(seen.get(), 999);
}
