use std::cell::RefCell;
use std::hint::black_box;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use brul::gui::{ImeKind, KeyModifiers, KeyPress, Size, WidgetTree};
use brul::headless::{FrameStages, Headless};
use brul::{Runtime, ThemeChannel, ThemeIndex, WindowKey};
use brul_display_test::{Action, apply_action};
use brul_window::NoopPlatformBackendFactory;
use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, criterion_group, criterion_main};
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum RenderMode {
    Forced,
    IfDirty,
}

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
        let mut runtime = Runtime::from_defs(
            vec![window],
            move |component| {
                component.slot::<usize>("rows", 100_000)?.set(rows);
                component.slot::<i32>("scroll", 0)?;
                component.slot::<String>("focus", "note".to_owned())?;
                component.slot::<String>("sort", "none".to_owned())?;
                Ok(())
            },
            ThemeChannel::new(ThemeIndex::new(0)),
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

    fn step(&mut self, action: &Action) -> (Duration, Duration) {
        let started = Instant::now();
        let events = apply_action(&mut self.tree.borrow_mut(), action).expect("apply action");
        let input = started.elapsed();
        let started = Instant::now();
        if !events.is_empty() {
            self.runtime
                .dispatch(WindowKey(0), &events)
                .expect("dispatch");
        }
        self.runtime.flush().expect("flush");
        (input, started.elapsed())
    }

    fn render(&mut self, mode: RenderMode) -> FrameStages {
        let tree = &mut self.tree.borrow_mut();
        match mode {
            RenderMode::Forced => self.headless.render(tree, Duration::ZERO).expect("render"),
            RenderMode::IfDirty => {
                self.headless
                    .render_if_dirty(tree, Duration::ZERO)
                    .expect("render");
            }
        }
        self.headless.take_stages()
    }

    fn pixels(&self) -> Option<Vec<u8>> {
        self.headless.pixels()
    }

    fn finish_gpu(&mut self) {
        black_box(self.headless.pixels());
    }
}

struct StageReport {
    names: Vec<String>,
    samples: Vec<Vec<Duration>>,
}

impl StageReport {
    fn new(with_gpu: bool) -> Self {
        let mut names = vec!["input".to_owned(), "reactive".to_owned()];
        names.extend(
            FrameStages::default()
                .into_iter()
                .map(|(name, _)| name.to_owned()),
        );
        if with_gpu {
            names.push("gpu_complete".to_owned());
        }
        let samples = vec![Vec::new(); names.len()];
        Self { names, samples }
    }

    fn record(&mut self, input: Duration, reactive: Duration, stages: FrameStages) {
        self.samples[0].push(input);
        self.samples[1].push(reactive);
        for (index, (_, duration)) in stages.into_iter().enumerate() {
            self.samples[2 + index].push(duration);
        }
    }

    fn record_gpu_complete(&mut self, per_frame: Duration) {
        self.samples[self.names.len() - 1].push(per_frame);
    }

    fn print(&self, label: &str) {
        if self.samples.iter().all(Vec::is_empty) {
            return;
        }
        let mut line = format!("{label}:");
        for (name, values) in self.names.iter().zip(&self.samples) {
            let mut sorted = values.clone();
            sorted.sort_unstable();
            let median = quantile(&sorted, 50).as_secs_f64() * 1e6;
            let p95 = quantile(&sorted, 95).as_secs_f64() * 1e6;
            line.push_str(&format!(" {name} {median:.1}/{p95:.1} us"));
        }
        eprintln!("{line}");
    }
}

fn quantile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[(sorted.len() * percent / 100).min(sorted.len() - 1)]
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
        "scroll" => {
            probe.step(&Action::Hover(430, 400));
        }
        _ => {}
    }
    probe.render(RenderMode::Forced);
    probe.finish_gpu();
}

fn step_scenario(probe: &mut Probe, scenario: &str, iteration: usize) -> (Duration, Duration) {
    let mut input = Duration::ZERO;
    let mut reactive = Duration::ZERO;
    let mut action = |probe: &mut Probe, event: &Action| {
        let (step_input, step_reactive) = probe.step(event);
        input += step_input;
        reactive += step_reactive;
    };
    match scenario {
        "stable" | "stable-idle" => {}
        "hover" => {
            let y = if iteration % 2 == 0 { 281 } else { 315 };
            action(probe, &Action::Hover(430, y));
        }
        "scroll" => {
            let dy = if iteration % 2 == 0 { -3 } else { 3 };
            action(probe, &Action::Wheel(430, 400, dy));
        }
        "type" | "cell_edit" => {
            for event in type_x_and_backspace() {
                action(probe, &event);
            }
        }
        "add_delete" => {
            for event in click(802, 30) {
                action(probe, &event);
            }
            for event in click(844, 30) {
                action(probe, &event);
            }
        }
        "sort" => {
            for event in click(430, 236) {
                action(probe, &event);
            }
        }
        _ => {}
    }
    (input, reactive)
}

fn assert_frame_valid(probe: &mut Probe, label: &str) {
    let frame = probe.pixels().expect("readback");
    assert_eq!(
        frame.len(),
        (WIDTH * HEIGHT * 4) as usize,
        "{label}: frame size"
    );
    assert!(
        frame.iter().any(|&value| value != 0),
        "{label}: empty frame"
    );
}

fn assert_scene_changes(probe: &mut Probe, scenario: &str, mode: RenderMode) {
    let before = probe.pixels().expect("readback");
    step_scenario(probe, scenario, 1);
    probe.render(mode);
    let after = probe.pixels().expect("readback");
    assert_ne!(before, after, "{scenario}: pixels did not change");
    match scenario {
        "hover" => {
            probe.step(&Action::Hover(120, 80));
        }
        "scroll" => {
            probe.step(&Action::Wheel(430, 400, -3));
        }
        _ => {}
    }
    probe.render(RenderMode::Forced);
    probe.finish_gpu();
}

fn bench_case(c: &mut Criterion, rows: usize, scenario: &str, mode: RenderMode, with_gpu: bool) {
    let mut probe = Probe::new(rows);
    prepare(&mut probe, scenario);
    assert_frame_valid(&mut probe, scenario);
    if matches!(scenario, "hover" | "scroll") {
        assert_scene_changes(&mut probe, scenario, mode);
    }

    let group_name = if with_gpu {
        format!("manual_table/gpu/{rows}")
    } else {
        format!("manual_table/cpu/{rows}")
    };
    let mut group: BenchmarkGroup<'_, WallTime> = c.benchmark_group(group_name);
    group.sample_size(10);
    group.warm_up_time(Duration::from_millis(100));
    group.measurement_time(Duration::from_millis(300));
    let mut report = StageReport::new(with_gpu);
    let mut iteration = 0usize;
    group.bench_function(scenario, |b| {
        b.iter_custom(|iters| {
            let started = Instant::now();
            for _ in 0..iters {
                let (input, reactive) = step_scenario(&mut probe, scenario, iteration);
                let stages = probe.render(mode);
                report.record(input, reactive, stages);
                iteration += 1;
            }
            if with_gpu {
                probe.finish_gpu();
                report.record_gpu_complete(started.elapsed() / iters as u32);
            }
            started.elapsed()
        });
    });
    group.finish();
    let label = format!(
        "manual_table/{}/{scenario}/{}",
        rows,
        if with_gpu { "gpu" } else { "cpu" }
    );
    let label = match mode {
        RenderMode::Forced => label,
        RenderMode::IfDirty => format!("{label}/incremental"),
    };
    report.print(&label);
}

fn bench_table(c: &mut Criterion) {
    for rows in ROW_COUNTS {
        for scenario in SCENARIOS {
            bench_case(c, rows, scenario, RenderMode::Forced, false);
        }
        bench_case(c, rows, "stable-idle", RenderMode::IfDirty, false);
        for scenario in GPU_SCENARIOS {
            bench_case(c, rows, scenario, RenderMode::Forced, true);
            bench_case(c, rows, scenario, RenderMode::IfDirty, true);
        }
    }
}

criterion_group!(benches, bench_table);
criterion_main!(benches);
