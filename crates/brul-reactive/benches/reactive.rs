use std::hint::black_box;
use std::time::Duration;

use brul_reactive::{Effect, Reactive, Signal};
use criterion::{Criterion, criterion_group, criterion_main};

fn chain(c: &mut Criterion) {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let mut group = c.benchmark_group("chain");
    group
        .sample_size(50)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2));

    for size in [10, 100, 1000] {
        let source = graph.signal(0i32);
        let source_read = source.clone();
        let mut last = graph.memo(move || source_read.get());
        for _ in 1..size {
            let previous = last;
            last = graph.memo(move || previous.get() + 1);
        }
        let _effect = graph.effect(move || {
            black_box(last.get());
        });
        let mut value = 0i32;
        group.bench_function(format!("{size}"), |b| {
            b.iter(|| {
                value = value.wrapping_add(1);
                source.set(black_box(value));
                reactive.flush();
            });
        });
    }

    group.finish();
}

fn diamond(c: &mut Criterion) {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let mut group = c.benchmark_group("diamond");
    group
        .sample_size(50)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2));

    let source = graph.signal(0i32);
    let left_read = source.clone();
    let right_read = source.clone();
    let left = graph.memo(move || left_read.get() + 1);
    let right = graph.memo(move || right_read.get() * 2);
    let joined = graph.memo(move || left.get() + right.get());
    let _effect = graph.effect(move || {
        black_box(joined.get());
    });
    let mut value = 0i32;

    group.bench_function("join", |b| {
        b.iter(|| {
            value = value.wrapping_add(1);
            source.set(black_box(value));
            reactive.flush();
        });
    });

    group.finish();
}

fn many_subscribers(c: &mut Criterion) {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let mut group = c.benchmark_group("many_subscribers");
    group
        .sample_size(50)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2));

    for size in [10, 100, 1000] {
        let source = graph.signal(0i32);
        let reader = source.clone();
        let _effects: Vec<Effect> = (0..size)
            .map(|_| {
                let reader = reader.clone();
                graph.effect(move || {
                    black_box(reader.get());
                })
            })
            .collect();
        let mut value = 0i32;
        group.bench_function(format!("{size}"), |b| {
            b.iter(|| {
                value = value.wrapping_add(1);
                source.set(black_box(value));
                reactive.flush();
            });
        });
    }

    group.finish();
}

fn batched_writes(c: &mut Criterion) {
    let reactive = Reactive::new();
    let graph = reactive.handle();

    let mut group = c.benchmark_group("batched_writes");
    group
        .sample_size(50)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2));

    for size in [10, 100] {
        let signals: Vec<Signal<i32>> = (0..size).map(|value| graph.signal(value)).collect();
        let read = signals.clone();
        let _effect = graph.effect(move || {
            for signal in &read {
                black_box(signal.get());
            }
        });
        let mut value = 0i32;
        group.bench_function(format!("{size}"), |b| {
            b.iter(|| {
                value = value.wrapping_add(1);
                graph.batch(|| {
                    for signal in &signals {
                        signal.set(black_box(value));
                    }
                });
                reactive.flush();
            });
        });
    }

    group.finish();
}

criterion_group!(benches, chain, diamond, many_subscribers, batched_writes);
criterion_main!(benches);
