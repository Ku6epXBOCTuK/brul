use std::cell::RefCell;
use std::hint::black_box;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use brul::gui::{ImeKind, KeyModifiers, KeyPress, Size, WidgetTree};
use brul::headless::{FrameStages, Headless, Stage};
use brul::{Runtime, ThemeChannel, ThemeIndex, WindowKey};
use brul_display_test::{Action, apply_action};
use brul_window::NoopPlatformBackendFactory;
use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, criterion_group, criterion_main};
use manual_table::layout::{HEIGHT, WIDTH};
use manual_table::view;

const ROW_COUNTS: [usize; 3] = [1_000, 10_000, 100_000];
const CORE_SCENARIOS: [Scenario; 3] = [Scenario::Stable, Scenario::Hover, Scenario::Scroll];
const EXTRA_SCENARIOS: [Scenario; 4] = [
    Scenario::Type,
    Scenario::CellEdit,
    Scenario::AddDelete,
    Scenario::Sort,
];
const STAGE_WARMUP_CYCLES: usize = 4;
const STAGE_BATCHES: usize = 10;
const STAGE_BATCH_CYCLES: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Policy {
    Forced,
    Incremental,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    Stable,
    StableIdle,
    Hover,
    Scroll,
    Type,
    CellEdit,
    AddDelete,
    Sort,
}

impl std::fmt::Display for Scenario {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl Scenario {
    fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::StableIdle => "stable-idle",
            Self::Hover => "hover",
            Self::Scroll => "scroll",
            Self::Type => "type",
            Self::CellEdit => "cell_edit",
            Self::AddDelete => "add_delete",
            Self::Sort => "sort",
        }
    }

    fn id(self, policy: Policy) -> String {
        match policy {
            Policy::Forced => self.name().to_owned(),
            Policy::Incremental => format!("{}-incremental", self.name()),
        }
    }

    fn cycle_len(self) -> usize {
        match self {
            Self::Hover | Self::Scroll => 2,
            _ => 1,
        }
    }

    fn check_change(self) -> bool {
        matches!(self, Self::Hover | Self::Scroll)
    }

    fn reversible(self) -> bool {
        matches!(
            self,
            Self::Stable | Self::StableIdle | Self::Hover | Self::Scroll
        )
    }

    fn prepare(self, probe: &mut Probe) {
        for action in [
            Action::Ime(ImeKind::Disabled),
            key("Escape"),
            Action::Hover(120, 80),
        ] {
            probe.step(&action);
        }
        match self {
            Self::Type => {
                for action in click(120, 80) {
                    probe.step(&action);
                }
            }
            Self::CellEdit => {
                for action in click(430, 281) {
                    probe.step(&action);
                }
                for action in click(430, 281) {
                    probe.step(&action);
                }
                probe.step(&key("Enter"));
            }
            Self::AddDelete => {
                for action in click(430, 281) {
                    probe.step(&action);
                }
            }
            Self::Scroll => {
                probe.step(&Action::Hover(430, 400));
            }
            Self::Stable | Self::StableIdle | Self::Hover | Self::Sort => {}
        }
        probe.render(Policy::Forced);
        probe.finish_gpu();
    }

    fn apply(self, probe: &mut Probe, iteration: usize) -> (Duration, Duration) {
        let mut input = Duration::ZERO;
        let mut reactive = Duration::ZERO;
        let mut action = |probe: &mut Probe, event: &Action| {
            let (step_input, step_reactive) = probe.step(event);
            input += step_input;
            reactive += step_reactive;
        };
        match self {
            Self::Stable | Self::StableIdle => {}
            Self::Hover => {
                let (x, y) = if iteration % 2 == 0 {
                    (430, 281)
                } else {
                    (120, 80)
                };
                action(probe, &Action::Hover(x, y));
            }
            Self::Scroll => {
                let dy = if iteration % 2 == 0 { 3 } else { -3 };
                action(probe, &Action::Wheel(430, 400, dy));
            }
            Self::Type | Self::CellEdit => {
                for event in type_x_and_backspace() {
                    action(probe, &event);
                }
            }
            Self::AddDelete => {
                for event in click(802, 30) {
                    action(probe, &event);
                }
                for event in click(844, 30) {
                    action(probe, &event);
                }
            }
            Self::Sort => {
                for event in click(430, 236) {
                    action(probe, &event);
                }
            }
        }
        (input, reactive)
    }

    fn run_cycle(self, probe: &mut Probe, policy: Policy, iteration: usize) {
        for step in 0..self.cycle_len() {
            self.apply(probe, iteration + step);
            probe.render(policy);
        }
    }
}

struct Probe {
    runtime: Runtime<manual_table::app::TableAppState>,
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
        let mut headless = Headless::new(window.config.clone(), size).expect("headless GPU");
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
            Some(headless.gpu().clone()),
        )
        .expect("runtime");
        let key = WindowKey(0);
        let body = runtime.create(key, None).expect("window body");
        drop(body.commands);
        let brul::NativeWindowContent::Tree(tree) = body.content else {
            panic!("benchmark requires a widget tree");
        };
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

    fn render(&mut self, policy: Policy) -> FrameStages {
        let tree = &mut self.tree.borrow_mut();
        match policy {
            Policy::Forced => {
                self.headless.render(tree, Duration::ZERO).expect("render");
            }
            Policy::Incremental => {
                let _ = self
                    .headless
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

#[derive(Default)]
struct StageSamples {
    input: Vec<Duration>,
    reactive: Vec<Duration>,
    stages: [Vec<Duration>; Stage::COUNT],
    gpu_complete: Vec<Duration>,
}

impl StageSamples {
    fn record(&mut self, input: Duration, reactive: Duration, stages: FrameStages) {
        self.input.push(input);
        self.reactive.push(reactive);
        for (stage, duration) in stages {
            self.stages[stage as usize].push(duration);
        }
    }

    fn record_gpu_complete(&mut self, per_frame: Duration) {
        self.gpu_complete.push(per_frame);
    }

    fn print(&self, label: &str) {
        let mut sorted = self.cpu();
        sorted.sort_unstable();
        let mut line = format!(
            "{label}: cpu {}/{}",
            format_us(quantile(&sorted, 50)),
            format_us(quantile(&sorted, 95))
        );
        let mut parts = vec![("input", &self.input), ("reactive", &self.reactive)];
        for stage in Stage::ALL {
            parts.push((stage.as_str(), &self.stages[stage as usize]));
        }
        for (name, values) in parts {
            let mut sorted = values.clone();
            sorted.sort_unstable();
            line.push_str(&format!(
                " {name} {}/{}",
                format_us(quantile(&sorted, 50)),
                format_us(quantile(&sorted, 95))
            ));
        }
        if !self.gpu_complete.is_empty() {
            let mut sorted = self.gpu_complete.clone();
            sorted.sort_unstable();
            line.push_str(&format!(
                " gpu_complete {}/{}",
                format_us(quantile(&sorted, 50)),
                format_us(quantile(&sorted, 95))
            ));
        }
        eprintln!("{line}");
    }

    fn cpu(&self) -> Vec<Duration> {
        (0..self.input.len())
            .map(|index| {
                let mut total = self.input[index] + self.reactive[index];
                for stage in Stage::ALL {
                    total += self.stages[stage as usize][index];
                }
                total
            })
            .collect()
    }
}

fn format_us(duration: Duration) -> String {
    format!("{:.1} us", duration.as_secs_f64() * 1e6)
}

fn quantile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[((sorted.len() - 1) * percent) / 100]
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

fn assert_frame_valid(frame: &[u8], label: &str) {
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

fn assert_scene_changes(probe: &mut Probe, scenario: Scenario, policy: Policy, canonical: &[u8]) {
    scenario.apply(probe, 0);
    probe.render(policy);
    let after = probe.pixels().expect("readback");
    assert_ne!(
        canonical,
        after,
        "{}: pixels did not change",
        scenario.name()
    );
    for iteration in 1..scenario.cycle_len() {
        scenario.apply(probe, iteration);
        probe.render(policy);
    }
    assert_eq!(
        probe.pixels().expect("readback"),
        canonical,
        "{}: scene did not return to initial state",
        scenario.name()
    );
    probe.finish_gpu();
}

fn assert_canonical(probe: &Probe, canonical: &[u8], label: &str) {
    let frame = probe.pixels().expect("readback");
    let first_diff = frame.iter().zip(canonical).position(|(a, b)| a != b);
    assert_eq!(
        frame,
        canonical,
        "{label}: scene did not return to initial state, first diff {first_diff:?}, len {} vs {}",
        frame.len(),
        canonical.len()
    );
}

fn sample_stages(
    probe: &mut Probe,
    scenario: Scenario,
    policy: Policy,
    with_gpu: bool,
    canonical: &[u8],
) -> StageSamples {
    for _ in 0..STAGE_WARMUP_CYCLES {
        scenario.run_cycle(probe, policy, 0);
        if with_gpu {
            probe.finish_gpu();
        }
    }
    if scenario.reversible() {
        assert_canonical(probe, canonical, scenario.name());
    }

    let mut samples = StageSamples::default();
    for _ in 0..STAGE_BATCHES {
        let started = Instant::now();
        let mut iterations = 0usize;
        for _ in 0..STAGE_BATCH_CYCLES {
            for iteration in 0..scenario.cycle_len() {
                let (input, reactive) = scenario.apply(probe, iteration);
                let stages = probe.render(policy);
                samples.record(input, reactive, stages);
                iterations += 1;
            }
        }
        if with_gpu {
            probe.finish_gpu();
            samples.record_gpu_complete(started.elapsed() / iterations as u32);
        }
    }
    if scenario.reversible() {
        assert_canonical(probe, canonical, scenario.name());
    }
    samples
}

fn bench_case(c: &mut Criterion, rows: usize, scenario: Scenario, policy: Policy, with_gpu: bool) {
    let mut probe = Probe::new(rows);
    scenario.prepare(&mut probe);
    let canonical = probe.pixels().expect("readback");
    assert_frame_valid(&canonical, scenario.name());
    if scenario.check_change() {
        assert_scene_changes(&mut probe, scenario, policy, &canonical);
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
    group.bench_function(scenario.id(policy), |b| {
        b.iter_custom(|iters| {
            let cycle_len = scenario.cycle_len() as u64;
            let iters = (iters / cycle_len).max(1) * cycle_len;
            let started = Instant::now();
            for iteration in 0..iters {
                scenario.apply(&mut probe, iteration as usize);
                probe.render(policy);
            }
            if with_gpu {
                probe.finish_gpu();
            }
            let elapsed = started.elapsed();
            if scenario.reversible() {
                assert_canonical(&probe, &canonical, scenario.name());
            }
            elapsed
        });
    });
    group.finish();

    let samples = sample_stages(&mut probe, scenario, policy, with_gpu, &canonical);
    let label = format!(
        "manual_table/{}/{scenario}/{}",
        rows,
        if with_gpu { "gpu" } else { "cpu" }
    );
    let label = match policy {
        Policy::Forced => label,
        Policy::Incremental => format!("{label}/incremental"),
    };
    samples.print(&label);
}

fn bench_table(c: &mut Criterion) {
    for rows in ROW_COUNTS {
        for scenario in CORE_SCENARIOS {
            bench_case(c, rows, scenario, Policy::Forced, false);
            bench_case(c, rows, scenario, Policy::Incremental, false);
            bench_case(c, rows, scenario, Policy::Forced, true);
            bench_case(c, rows, scenario, Policy::Incremental, true);
        }
        for scenario in EXTRA_SCENARIOS {
            bench_case(c, rows, scenario, Policy::Forced, false);
        }
        bench_case(c, rows, Scenario::StableIdle, Policy::Incremental, false);
    }
}

criterion_group!(benches, bench_table);
criterion_main!(benches);
