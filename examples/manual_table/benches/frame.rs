use std::cell::RefCell;
use std::hint::black_box;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use brul::gui::{ImeKind, KeyModifiers, KeyPress, Size, WidgetTree};
use brul::headless::Headless;
use brul::{Runtime, ThemeChannel, ThemeIndex, Value, WindowKey};
use brul_display_test::{Action, apply_action};
use brul_window::NoopPlatformBackendFactory;
use criterion::{Criterion, criterion_group, criterion_main};
use manual_table::layout::{HEIGHT, WIDTH};
use manual_table::view;

const ROW_COUNTS: [usize; 3] = [1_000, 10_000, 100_000];
const SCENARIOS: [&str; 7] = [
    "stable",
    "hover",
    "scroll",
    "type",
    "cell_edit",
    "add_delete",
    "sort",
];
const GPU_SCENARIOS: [&str; 3] = ["stable", "hover", "scroll"];

struct Probe {
    runtime: Runtime,
    tree: Rc<RefCell<WidgetTree>>,
    headless: Headless,
}

impl Probe {
    fn new(rows: usize) -> Self {
        let window = view::window();
        let size = Size {
            width: WIDTH,
            height: HEIGHT,
        };
        let seeds: Vec<(&'static str, Value)> = vec![
            ("rows", Value::from(rows as f64)),
            ("scroll", Value::from(0.0)),
            ("focus", Value::from("note")),
            ("sort", Value::from("none")),
        ];
        let mut runtime = Runtime::from_defs(
            vec![window],
            None,
            view::names(),
            ThemeChannel::new(ThemeIndex::new(0)),
            &seeds,
            None,
            Arc::new(NoopPlatformBackendFactory),
        )
        .expect("runtime");
        let key = WindowKey(0);
        let spec = runtime.create(key).expect("window spec");
        drop(spec.commands);
        let tree = spec.tree;
        let mut headless = Headless::new(spec.config, size).expect("headless GPU");
        headless.layout(&mut tree.borrow_mut()).expect("layout");
        runtime.flush().expect("flush");
        Self {
            runtime,
            tree,
            headless,
        }
    }

    fn step(&mut self, action: &Action) {
        let events = apply_action(&mut self.tree.borrow_mut(), action).expect("apply action");
        if !events.is_empty() {
            self.runtime
                .dispatch(WindowKey(0), &events)
                .expect("dispatch");
        }
        self.runtime.flush().expect("flush");
    }

    fn render(&mut self) {
        self.headless
            .render(&mut self.tree.borrow_mut(), Duration::ZERO)
            .expect("render");
    }

    fn finish_gpu(&mut self) {
        black_box(self.headless.pixels());
    }
}

fn click(x: i32, y: i32) -> [Action; 3] {
    [
        Action::Hover(x, y),
        Action::Press(x, y),
        Action::Release(x, y),
    ]
}

fn key(code: &str) -> Action {
    Action::Key(KeyPress::from(code), KeyModifiers::default())
}

fn type_x_and_backspace() -> [Action; 2] {
    [key("x"), key("Backspace")]
}

fn prepare(probe: &mut Probe, scenario: &str) {
    for action in [
        Action::Ime(ImeKind::Disabled),
        key("Escape"),
        Action::Hover(120, 80),
    ] {
        probe.step(&action);
    }
    match scenario {
        "type" => {
            for action in click(120, 80) {
                probe.step(&action);
            }
        }
        "cell_edit" => {
            for action in click(430, 281) {
                probe.step(&action);
            }
            for action in click(430, 281) {
                probe.step(&action);
            }
            probe.step(&key("Enter"));
        }
        "add_delete" => {
            for action in click(430, 281) {
                probe.step(&action);
            }
        }
        _ => {}
    }
    probe.render();
    probe.finish_gpu();
}

fn step_scenario(probe: &mut Probe, scenario: &str, iteration: usize) {
    match scenario {
        "stable" => {}
        "hover" => {
            let x = if iteration % 2 == 0 { 430 } else { 520 };
            probe.step(&Action::Hover(x, 281));
        }
        "scroll" => {
            let dy = if iteration % 2 == 0 { -3 } else { 3 };
            probe.step(&Action::Wheel(430, 400, dy));
        }
        "type" | "cell_edit" => {
            for action in type_x_and_backspace() {
                probe.step(&action);
            }
        }
        "add_delete" => {
            for action in click(802, 30) {
                probe.step(&action);
            }
            for action in click(844, 30) {
                probe.step(&action);
            }
        }
        "sort" => {
            for action in click(430, 236) {
                probe.step(&action);
            }
        }
        _ => {}
    }
    probe.render();
}

fn bench_table(c: &mut Criterion) {
    for rows in ROW_COUNTS {
        let mut probe = Probe::new(rows);
        probe.render();
        probe.finish_gpu();

        let mut cpu_group = c.benchmark_group(format!("manual_table/cpu/{rows}"));
        cpu_group.sample_size(10);
        cpu_group.warm_up_time(Duration::from_millis(100));
        cpu_group.measurement_time(Duration::from_millis(300));
        for scenario in SCENARIOS {
            let mut instance = Probe::new(rows);
            prepare(&mut instance, scenario);
            let mut iteration = 0usize;
            cpu_group.bench_function(scenario, |b| {
                b.iter(|| {
                    step_scenario(&mut instance, scenario, iteration);
                    iteration += 1;
                });
            });
        }
        cpu_group.finish();

        let mut gpu_group = c.benchmark_group(format!("manual_table/gpu/{rows}"));
        gpu_group.sample_size(10);
        gpu_group.warm_up_time(Duration::from_millis(100));
        gpu_group.measurement_time(Duration::from_millis(300));
        for scenario in GPU_SCENARIOS {
            let mut instance = Probe::new(rows);
            prepare(&mut instance, scenario);
            let mut iteration = 0usize;
            gpu_group.bench_function(scenario, |b| {
                b.iter_custom(|iters| {
                    let start = Instant::now();
                    for _ in 0..iters {
                        step_scenario(&mut instance, scenario, iteration);
                        iteration += 1;
                    }
                    instance.finish_gpu();
                    start.elapsed()
                });
            });
        }
        gpu_group.finish();
    }
}

criterion_group!(benches, bench_table);
criterion_main!(benches);
