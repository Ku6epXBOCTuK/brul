use std::hint::black_box;
use std::time::Duration;

use brul::{Component, Scope};
use criterion::{Criterion, criterion_group, criterion_main};

fn prop_component() -> Component {
    let reactive = brul::Reactive::new();
    let graph = reactive.handle();
    let mut component = Component::new(graph);
    component
        .slot::<String>("icon", "folder".to_owned())
        .expect("slot");
    component
        .slot::<String>("name", "projects".to_owned())
        .expect("slot");
    component
        .slot::<String>("path", "C:/projects".to_owned())
        .expect("slot");
    component.slot::<bool>("selected", false).expect("slot");
    component
}

fn group<'a>(
    c: &'a mut Criterion,
    name: &str,
) -> criterion::BenchmarkGroup<'a, criterion::measurement::WallTime> {
    let mut group = c.benchmark_group(name);
    group
        .sample_size(50)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(2));
    group
}

fn read(c: &mut Criterion) {
    let mut group = group(c, "read");
    let mut property = prop_component();
    group.bench_function("property_string", |b| {
        b.iter(|| {
            black_box(
                property
                    .slot::<String>("name", String::new())
                    .expect("slot")
                    .get(),
            )
        });
    });
    group.bench_function("property_scalar", |b| {
        b.iter(|| {
            black_box(
                property
                    .slot::<bool>("selected", false)
                    .expect("slot")
                    .get(),
            )
        });
    });
    let scope = Scope::each(0.0_f64);
    group.bench_function("each_scope", |b| {
        b.iter(|| black_box(scope));
    });
    group.finish();
}

fn binding(c: &mut Criterion) {
    let mut group = group(c, "binding");
    let scope = Scope::each(0.0_f64);
    let mut component = prop_component();
    group.bench_function("props_read", |b| {
        b.iter(|| {
            component.set_scope(scope);
            black_box(
                component
                    .slot::<String>("icon", String::new())
                    .expect("slot")
                    .get(),
            );
            black_box(
                component
                    .slot::<String>("name", String::new())
                    .expect("slot")
                    .get(),
            );
            black_box(
                component
                    .slot::<String>("path", String::new())
                    .expect("slot")
                    .get(),
            );
        });
    });
    group.bench_function("scope_swap", |b| {
        b.iter(|| {
            component.set_scope(scope);
        });
    });
    group.finish();
}

criterion_group!(benches, read, binding);
criterion_main!(benches);
