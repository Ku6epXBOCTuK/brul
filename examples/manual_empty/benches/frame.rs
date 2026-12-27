use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use brul::gui::Size;
use brul::headless::RawHeadless;
use brul::{DispatchEvent, RawDraw, RawEvent, RawRuntime, RawUiEvent, WindowKey};
use criterion::{Criterion, criterion_group, criterion_main};
use manual_empty::view;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        if new_size > layout.size() {
            BYTES.fetch_add(new_size - layout.size(), Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn reset_allocations() {
    ALLOCATIONS.store(0, Ordering::Relaxed);
    BYTES.store(0, Ordering::Relaxed);
}

fn allocation_snapshot() -> (usize, usize) {
    (
        ALLOCATIONS.load(Ordering::Relaxed),
        BYTES.load(Ordering::Relaxed),
    )
}

fn probe() -> (RawRuntime<view::EmptyApp>, RawHeadless, Box<dyn RawDraw>) {
    let mut runtime = RawRuntime::with_app(vec![view::raw_window()], Rc::new(view::EmptyApp))
        .expect("raw runtime");
    let (config, draw) = runtime.create_raw(WindowKey(0)).expect("raw window");
    let headless = RawHeadless::new(
        config,
        Size {
            width: view::WIDTH,
            height: view::HEIGHT,
        },
    )
    .expect("headless raw GPU");
    (runtime, headless, draw)
}

fn draw(headless: &mut RawHeadless, draw: &mut dyn RawDraw) {
    headless.render_raw(draw).expect("empty draw");
}

fn bench_empty(c: &mut Criterion) {
    let (mut runtime, mut headless, mut target) = probe();
    for _ in 0..4 {
        draw(&mut headless, target.as_mut());
        black_box(headless.pixels());
    }
    reset_allocations();
    draw(&mut headless, target.as_mut());
    let (calls, bytes) = allocation_snapshot();
    println!("empty allocations calls={calls} bytes={bytes}");

    let mut group = c.benchmark_group("empty/cpu_frame");
    group.sample_size(20);
    group.warm_up_time(Duration::from_millis(250));
    group.measurement_time(Duration::from_millis(500));
    group.bench_function("stable", |b| {
        b.iter(|| draw(&mut headless, target.as_mut()));
    });
    group.finish();

    let mut group = c.benchmark_group("empty/gpu_frame");
    group.sample_size(20);
    group.warm_up_time(Duration::from_millis(250));
    group.measurement_time(Duration::from_millis(500));
    group.bench_function("stable", |b| {
        b.iter_custom(|iters| {
            let start = Instant::now();
            for _ in 0..iters {
                draw(&mut headless, target.as_mut());
            }
            black_box(headless.pixels());
            start.elapsed()
        });
    });
    group.finish();

    let events = [DispatchEvent::Raw(RawUiEvent::window(RawEvent::paste(
        "hi".to_owned(),
    )))];
    let mut group = c.benchmark_group("empty/input_latency");
    group.sample_size(20);
    group.warm_up_time(Duration::from_millis(250));
    group.measurement_time(Duration::from_millis(500));
    group.bench_function("paste", |b| {
        b.iter_custom(|iters| {
            let start = Instant::now();
            for _ in 0..iters {
                runtime
                    .dispatch(WindowKey(0), &events)
                    .expect("raw dispatch");
                draw(&mut headless, target.as_mut());
            }
            black_box(headless.pixels());
            start.elapsed()
        });
    });
    group.finish();

    let mut group = c.benchmark_group("empty/cold_start");
    group.sample_size(10);
    group.warm_up_time(Duration::from_millis(250));
    group.measurement_time(Duration::from_millis(500));
    group.bench_function("first_frame", |b| {
        b.iter(|| {
            let (_, mut headless, mut target) = probe();
            draw(&mut headless, target.as_mut());
            black_box(headless.pixels());
        });
    });
    group.finish();
}

criterion_group!(benches, bench_empty);
criterion_main!(benches);
