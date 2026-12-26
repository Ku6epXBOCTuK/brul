use std::alloc::{GlobalAlloc, Layout as AllocLayout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use brul::gui::{
    Dimension, LayoutStyle, NODE_SIZES, Size, StyleSet, StyleState, TextEngine, TextStyle,
    Transitions, Widget, WidgetId, WidgetStyle, WidgetStylePatch, WidgetTree,
};
use criterion::{Criterion, Throughput, criterion_group, criterion_main};

const VIEWPORT: Size = Size {
    width: 800,
    height: 600,
};
const SCALE: f32 = 1.0;
const SIZES: [usize; 3] = [60, 500, 2000];
const SAMPLES: usize = 200;
const ADVANCE_DELTA: Duration = Duration::from_millis(1);

struct CountingAllocator;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: AllocLayout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: AllocLayout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: AllocLayout, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn counts() -> (usize, usize) {
    (
        ALLOCATIONS.load(Ordering::Relaxed),
        BYTES.load(Ordering::Relaxed),
    )
}

fn description(target: usize) -> (Widget, usize, Vec<WidgetId>) {
    let rows = ((target - 1) as f64).sqrt().floor() as usize;
    let leaves = target - 1 - rows;
    let base_cols = leaves / rows;
    let extra = leaves % rows;
    let row_style = LayoutStyle {
        width: Dimension::Percent(100.0),
        height: Dimension::Px(24),
        gap: 4,
        ..LayoutStyle::default()
    };
    let cell_style = LayoutStyle {
        width: Dimension::Percent(100.0),
        height: Dimension::Px(16),
        ..LayoutStyle::default()
    };
    let cell_styles = StyleSet::new(WidgetStyle::default())
        .with(
            StyleState::Hovered,
            WidgetStylePatch {
                opacity: Some(0.5),
                ..WidgetStylePatch::DEFAULT
            },
        )
        .with_transitions(Transitions {
            opacity: Some(Duration::from_secs(10)),
            ..Transitions::default()
        });
    let mut id = 1u32;
    let mut next_id = || {
        let value = WidgetId::new(id);
        id += 1;
        value
    };
    let mut nodes = 1;
    let mut leaf_ids = Vec::with_capacity(leaves);
    let children = (0..rows)
        .map(|row| {
            nodes += 1;
            let cols = base_cols + usize::from(row < extra);
            let cells = (0..cols)
                .map(|_| {
                    nodes += 1;
                    let leaf_id = next_id();
                    leaf_ids.push(leaf_id);
                    Widget::styled_text("x", TextStyle::default())
                        .with_id(leaf_id)
                        .with_layout(cell_style.clone())
                        .with_styles(cell_styles.clone())
                })
                .collect();
            Widget::row(cells)
                .with_id(next_id())
                .with_layout(row_style.clone())
        })
        .collect();
    (
        Widget::column(children)
            .with_id(next_id())
            .with_layout(LayoutStyle {
                width: Dimension::Percent(100.0),
                height: Dimension::Percent(100.0),
                gap: 2,
                ..LayoutStyle::default()
            }),
        nodes,
        leaf_ids,
    )
}

fn percentile(sorted: &[Duration], p: usize) -> Duration {
    let index = ((sorted.len() - 1) * p) / 100;
    sorted[index]
}

fn format_us(duration: Duration) -> String {
    format!("{:.1}", duration.as_secs_f64() * 1e6)
}

struct Bench {
    tree: WidgetTree,
    engine: TextEngine,
    first_id: WidgetId,
    leaf_ids: Vec<WidgetId>,
    target: usize,
}

fn prepare(target: usize) -> Bench {
    let (widget, actual, leaf_ids) = description(target);
    let first_id = widget.id();
    let mut tree = WidgetTree::new(widget);
    let mut engine = TextEngine::new();
    for _ in 0..2 {
        tree.layout(&mut engine, VIEWPORT, SCALE)
            .expect("bench tree is valid");
        tree.snapshot().expect("bench snapshot");
    }
    assert_eq!(actual, target);
    Bench {
        tree,
        engine,
        first_id,
        leaf_ids,
        target,
    }
}

fn warmup(bench: &mut Bench) {
    for _ in 0..10 {
        bench
            .tree
            .layout(black_box(&mut bench.engine), VIEWPORT, SCALE)
            .expect("bench tree is valid");
        let _ = bench.tree.snapshot().expect("bench snapshot");
        let _ = bench.tree.hit(12, 12);
    }
}

fn report(bench: &mut Bench) {
    warmup(bench);
    let mut times = Vec::with_capacity(SAMPLES);
    let mut allocs = Vec::with_capacity(SAMPLES);
    let before = counts();
    for _ in 0..SAMPLES {
        let started = Instant::now();
        bench
            .tree
            .layout(black_box(&mut bench.engine), VIEWPORT, SCALE)
            .expect("bench tree is valid");
        times.push(started.elapsed());
        allocs.push(counts().0 - before.0);
    }
    times.sort();
    let median = percentile(&times, 50);
    let p95 = percentile(&times, 95);
    println!(
        "topology/{}/layout: median {} us, p95 {} us, {:.1} allocs/op",
        bench.target,
        format_us(median),
        format_us(p95),
        allocs.iter().sum::<usize>() as f64 / SAMPLES as f64
    );

    let mut times = Vec::with_capacity(SAMPLES);
    let mut allocs = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let before = counts().0;
        let started = Instant::now();
        let _ = black_box(bench.tree.hit(black_box(12), black_box(12)));
        times.push(started.elapsed());
        allocs.push(counts().0 - before);
    }
    times.sort();
    println!(
        "topology/{}/hit: median {} us, p95 {} us, {:.1} allocs/op",
        bench.target,
        format_us(percentile(&times, 50)),
        format_us(percentile(&times, 95)),
        allocs.iter().sum::<usize>() as f64 / SAMPLES as f64
    );

    let mut times = Vec::with_capacity(SAMPLES);
    let mut allocs = Vec::with_capacity(SAMPLES);
    for at in 0..SAMPLES {
        bench.tree.set_hovered(bench.first_id, at % 2 == 0);
        let before = counts().0;
        let started = Instant::now();
        black_box(bench.tree.snapshot().expect("bench snapshot"));
        times.push(started.elapsed());
        allocs.push(counts().0 - before);
    }
    times.sort();
    println!(
        "topology/{}/snapshot-hover: median {} us, p95 {} us, {:.1} allocs/op",
        bench.target,
        format_us(percentile(&times, 50)),
        format_us(percentile(&times, 95)),
        allocs.iter().sum::<usize>() as f64 / SAMPLES as f64
    );
}

fn report_advance(bench: &mut Bench, label: &str, active: usize) {
    for &id in bench.leaf_ids.iter().take(active) {
        bench.tree.set_hovered(id, true);
    }
    for _ in 0..10 {
        black_box(bench.tree.animating());
        black_box(bench.tree.advance(ADVANCE_DELTA));
        let _ = bench.tree.snapshot().expect("bench snapshot");
    }
    let mut advance_times = Vec::with_capacity(SAMPLES);
    let mut animating_times = Vec::with_capacity(SAMPLES);
    let mut advance_allocs = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let before = counts().0;
        let started = Instant::now();
        black_box(bench.tree.advance(ADVANCE_DELTA));
        advance_times.push(started.elapsed());
        advance_allocs.push(counts().0 - before);
        let started = Instant::now();
        black_box(bench.tree.animating());
        animating_times.push(started.elapsed());
    }
    advance_times.sort();
    animating_times.sort();
    let avg_allocs = advance_allocs.iter().sum::<usize>() as f64 / SAMPLES as f64;
    println!(
        "topology/{}/advance-{}: median {} us, p95 {} us, {:.1} allocs/op",
        bench.target,
        label,
        format_us(percentile(&advance_times, 50)),
        format_us(percentile(&advance_times, 95)),
        avg_allocs
    );
    println!(
        "topology/{}/animating-{}: median {} us, p95 {} us",
        bench.target,
        label,
        format_us(percentile(&animating_times, 50)),
        format_us(percentile(&animating_times, 95))
    );
}

fn report_build(target: usize) {
    for _ in 0..10 {
        black_box(WidgetTree::new(description(target).0));
    }
    let mut total_allocs = Vec::with_capacity(SAMPLES);
    let mut times = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let widget = description(target).0;
        let total = counts().0;
        let started = Instant::now();
        black_box(WidgetTree::new(widget));
        times.push(started.elapsed());
        total_allocs.push(counts().0 - total);
    }
    times.sort();
    let tree_allocs = total_allocs.iter().sum::<usize>() as f64 / SAMPLES as f64;
    println!(
        "topology/{}/build: median {} us, p95 {} us, {:.1} tree allocs/op",
        target,
        format_us(percentile(&times, 50)),
        format_us(percentile(&times, 95)),
        tree_allocs
    );
}

fn measure(criterion: &mut Criterion) {
    println!(
        "topology/node-sizes: hot {} bytes, cold {} bytes, Widget {} bytes, WidgetTree {} bytes",
        NODE_SIZES.0,
        NODE_SIZES.1,
        size_of::<Widget>(),
        size_of::<WidgetTree>()
    );
    for &target in &SIZES {
        report_build(target);
        report(&mut prepare(target));
        report_advance(&mut prepare(target), "idle", 0);
        report_advance(&mut prepare(target), "one", 1);
        report_advance(&mut prepare(target), "active-10pct", target / 10);
    }

    let mut group = criterion.benchmark_group("tree_topology");
    for &target in &SIZES {
        let mut bench = prepare(target);
        group.throughput(Throughput::Elements(target as u64));
        group.bench_function(format!("layout/{target}"), |bencher| {
            bencher.iter(|| {
                bench
                    .tree
                    .layout(black_box(&mut bench.engine), VIEWPORT, SCALE)
                    .expect("bench tree is valid")
            });
        });
        group.bench_function(format!("hit/{target}"), |bencher| {
            bencher.iter(|| black_box(bench.tree.hit(black_box(12), black_box(12))));
        });
    }
    group.finish();
}

criterion_group!(benches, measure);
criterion_main!(benches);
