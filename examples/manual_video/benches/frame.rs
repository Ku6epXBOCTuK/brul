use std::cell::RefCell;
use std::hint::black_box;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use brul::gui::{DispatchEvent, KeyModifiers, KeyPress, Size, WidgetTree};
use brul::headless::{FrameStages, Headless, Stage};
use brul::{
    Event, FunctionName, Runtime, ThemeChannel, ThemeIndex, TimerOwner, UiEvent, WindowKey,
};
use brul_display_test::{Action, apply_action};
use brul_window::NoopPlatformBackendFactory;
use criterion::{Criterion, criterion_group, criterion_main};
use manual_video::scene::VideoScene;
use manual_video::view;

struct Probe {
    runtime: Runtime<manual_video::app::VideoAppState>,
    tree: Rc<RefCell<WidgetTree>>,
    headless: Headless,
}

impl Probe {
    fn new() -> Self {
        let window = view::window();
        let size = Size {
            width: view::WIDTH,
            height: view::HEIGHT,
        };
        let mut headless = Headless::new(window.config.clone(), size).expect("headless GPU");
        let mut runtime = Runtime::from_defs(
            vec![window],
            |component| view::seeds(component, &VideoScene::default()),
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

    fn tick(&mut self) -> (Duration, Duration) {
        let started = Instant::now();
        let event = DispatchEvent::Semantic(UiEvent::window(Event::timer(
            TimerOwner::new(0),
            FunctionName::from("tick"),
        )));
        self.runtime
            .dispatch(WindowKey(0), &[event])
            .expect("dispatch tick");
        let reactive = started.elapsed();
        let started = Instant::now();
        self.runtime.flush().expect("flush");
        (Duration::ZERO, reactive + started.elapsed())
    }

    fn input(&mut self, action: &Action) -> (Duration, Duration) {
        let started = Instant::now();
        let events = apply_action(&mut self.tree.borrow_mut(), action).expect("apply action");
        let input = started.elapsed();
        let started = Instant::now();
        if !events.is_empty() {
            self.runtime
                .dispatch(WindowKey(0), &events)
                .expect("dispatch input");
        }
        self.runtime.flush().expect("flush");
        (input, started.elapsed())
    }

    fn render(&mut self) -> FrameStages {
        self.headless
            .render(&mut self.tree.borrow_mut(), Duration::from_millis(16))
            .expect("render");
        self.headless.take_stages()
    }

    fn wait(&mut self) {
        black_box(self.headless.pixels());
    }
}

#[derive(Default)]
struct Samples {
    input: Vec<Duration>,
    reactive: Vec<Duration>,
    stages: [Vec<Duration>; Stage::COUNT],
}

impl Samples {
    fn record(&mut self, input: Duration, reactive: Duration, stages: FrameStages) {
        self.input.push(input);
        self.reactive.push(reactive);
        for (stage, duration) in stages {
            self.stages[stage as usize].push(duration);
        }
    }

    fn print(&self, label: &str) {
        let mut parts = vec![("input", &self.input), ("reactive", &self.reactive)];
        for stage in Stage::ALL {
            parts.push((stage.as_str(), &self.stages[stage as usize]));
        }
        let mut line = label.to_owned();
        for (name, values) in parts {
            let mut sorted = values.clone();
            sorted.sort_unstable();
            let median = sorted[sorted.len() / 2];
            line.push_str(&format!(" {name} {:.1}us", median.as_secs_f64() * 1e6));
        }
        eprintln!("{line}");
    }
}

fn benchmark_frame(criterion: &mut Criterion) {
    let mut probe = Probe::new();
    let mut samples = Samples::default();

    criterion
        .benchmark_group("video")
        .bench_function("frame", |bencher| {
            bencher.iter(|| {
                let (input, reactive) = black_box(probe.tick());
                let stages = probe.render();
                samples.record(input, reactive, stages);
            });
        })
        .bench_function("input", |bencher| {
            let mut toggle = false;
            bencher.iter(|| {
                let (x, y) = if toggle { (772, 617) } else { (230, 626) };
                toggle = !toggle;
                let (input, reactive) = black_box(probe.input(&Action::Press(x, y)));
                let _ = probe.input(&Action::Release(x, y));
                let stages = probe.render();
                samples.record(input, reactive, stages);
            });
        });

    samples.print("video frame stages (median)");

    criterion.bench_function("video/gpu_frame", |bencher| {
        bencher.iter_custom(|iters| {
            let start = Instant::now();
            for _ in 0..iters {
                black_box(probe.tick());
                probe.render();
            }
            probe.wait();
            start.elapsed()
        });
    });
}

fn benchmark_cold_start(criterion: &mut Criterion) {
    criterion.bench_function("video/cold_start", |bencher| {
        bencher.iter(|| {
            let mut probe = Probe::new();
            black_box(probe.render());
            black_box(probe.tick());
        });
    });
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

fn benchmark_interaction(criterion: &mut Criterion) {
    let mut probe = Probe::new();
    let mut samples = Samples::default();
    criterion.bench_function("video/key_step", |bencher| {
        bencher.iter(|| {
            let (input, reactive) = black_box(probe.input(&key("ArrowRight")));
            let stages = probe.render();
            samples.record(input, reactive, stages);
        });
    });
    criterion.bench_function("video/scrub", |bencher| {
        bencher.iter(|| {
            for action in click(772, 617) {
                let (input, reactive) = black_box(probe.input(&action));
                let stages = probe.render();
                samples.record(input, reactive, stages);
            }
        });
    });
    samples.print("video interaction stages (median)");
}

criterion_group!(
    benches,
    benchmark_frame,
    benchmark_cold_start,
    benchmark_interaction
);
criterion_main!(benches);
