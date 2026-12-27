use std::alloc::{GlobalAlloc, Layout as AllocLayout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use brul::gui::{
    Dimension, Dirty, Frame, LayoutStyle, Size, SnapshotContent, StyleSet, StyleState, TextEngine,
    TextStyle, Widget, WidgetId, WidgetStyle, WidgetStylePatch, WidgetTree, draw_commands,
};
use brul::{
    Backend, WindowConfig,
    headless::{Headless, Stage},
};

const VIEWPORT: Size = Size {
    width: 800,
    height: 600,
};
const SCALE: f32 = 1.0;
const FRAME_SIZE: (u32, u32) = (320, 200);
const SIZES: [usize; 5] = [100, 500, 2000, 5000, 10000];
const GLYPHS: [usize; 2] = [1, 8];
const DIRTY: [usize; 3] = [1, 10, 100];
const SAMPLES: usize = 100;
const GPU_SIZES: [usize; 3] = [500, 2000, 5000];
const GPU_SAMPLES: usize = 50;
const GPU_STAGES: [Stage; 3] = [Stage::Snapshot, Stage::GpuBuffers, Stage::Submit];

struct CountingAllocator;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: AllocLayout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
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

fn allocations() -> usize {
    ALLOCATIONS.load(Ordering::Relaxed)
}

fn percentile(sorted: &[Duration], p: usize) -> Duration {
    let index = ((sorted.len() - 1) * p) / 100;
    sorted[index]
}

fn format_us(duration: Duration) -> String {
    format!("{:.1}", duration.as_secs_f64() * 1e6)
}

struct Sample {
    times: Vec<Duration>,
    allocs: usize,
}

impl Sample {
    fn new() -> Self {
        Self {
            times: Vec::with_capacity(SAMPLES),
            allocs: 0,
        }
    }

    fn measure<T>(&mut self, state: &mut T, mut run: impl FnMut(&mut T)) {
        self.measure_with(state, |_| {}, &mut run);
    }

    fn measure_with<T>(
        &mut self,
        state: &mut T,
        mut setup: impl FnMut(&mut T),
        run: &mut impl FnMut(&mut T),
    ) {
        for _ in 0..SAMPLES {
            setup(state);
            let before = allocations();
            let started = Instant::now();
            run(state);
            self.times.push(started.elapsed());
            self.allocs += allocations() - before;
        }
        self.times.sort();
    }

    fn report(&self, label: &str) {
        println!(
            "{label}: median {} us, p95 {} us, {:.1} allocs/op",
            format_us(percentile(&self.times, 50)),
            format_us(percentile(&self.times, 95)),
            self.allocs as f64 / SAMPLES as f64
        );
    }
}

fn description(target: usize, glyphs: usize) -> (Widget, Vec<WidgetId>) {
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
    let cell_styles = StyleSet::new(WidgetStyle::default()).with(
        StyleState::Hovered,
        WidgetStylePatch {
            opacity: Some(0.5),
            ..WidgetStylePatch::DEFAULT
        },
    );
    let text = "x".repeat(glyphs);
    let mut id = 1u32;
    let mut next_id = || {
        let value = WidgetId::new(id);
        id += 1;
        value
    };
    let mut leaf_ids = Vec::with_capacity(leaves);
    let children = (0..rows)
        .map(|row| {
            let cols = base_cols + usize::from(row < extra);
            let cells = (0..cols)
                .map(|_| {
                    let leaf_id = next_id();
                    leaf_ids.push(leaf_id);
                    Widget::styled_text(&text, TextStyle::default())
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
        leaf_ids,
    )
}

fn cpu() {
    for &nodes in &SIZES {
        for &glyphs in &GLYPHS {
            let (widget, leaf_ids) = description(nodes, glyphs);
            let mut tree = WidgetTree::new(widget);
            let mut engine = TextEngine::new();
            let mut frame = Frame::new(FRAME_SIZE.0, FRAME_SIZE.1);
            let mut positions = Vec::new();
            let mut commands = Vec::new();
            for _ in 0..3 {
                tree.layout(&mut engine, VIEWPORT, SCALE).expect("layout");
                let _ = tree.snapshot().expect("snapshot");
            }
            println!("scale/cpu/{nodes}/{glyphs}");
            let label = format!("scale/cpu/{nodes}/{glyphs}/snapshot-full");
            let mut sample = Sample::new();
            sample.measure_with(
                &mut (&mut tree, &mut engine),
                |(tree, engine)| {
                    tree.layout(black_box(engine), VIEWPORT, SCALE)
                        .expect("layout");
                },
                &mut |(tree, _)| {
                    black_box(tree.snapshot().expect("snapshot"));
                },
            );
            sample.report(&label);
            let scene = tree.snapshot().expect("snapshot").clone();
            let glyph_total = scene
                .items
                .iter()
                .map(|item| match &item.content {
                    SnapshotContent::Text { layout } => {
                        layout.as_ref().map_or(0, |text| text.glyphs.len())
                    }
                    _ => 0,
                })
                .sum::<usize>();
            println!(
                "scale/cpu/{nodes}/{glyphs}/scene: items {}, glyphs {glyph_total}",
                scene.items.len()
            );

            let mut full = Sample::new();
            full.measure(&mut (), |_| {
                draw_commands(
                    &scene,
                    &Dirty::all(),
                    black_box(&mut engine),
                    SCALE,
                    &mut positions,
                    &mut commands,
                );
                black_box(commands.len());
            });
            full.report(&format!("scale/cpu/{nodes}/{glyphs}/commands-full"));

            let mut paint_full = Sample::new();
            paint_full.measure(&mut (), |_| {
                frame.paint(&scene, black_box(&mut engine), &Dirty::all(), SCALE);
                black_box(frame.pixels().as_ptr());
            });
            paint_full.report(&format!("scale/cpu/{nodes}/{glyphs}/paint-full"));

            for &dirty_count in &DIRTY {
                if dirty_count >= leaf_ids.len() {
                    continue;
                }
                let mut dirty = Dirty::default();
                dirty.extend_geometry(leaf_ids.iter().copied().take(dirty_count / 2));
                dirty.extend_visual(leaf_ids.iter().copied().take(dirty_count));
                let label = format!("scale/cpu/{nodes}/{glyphs}/dirty-{dirty_count}");

                let mut sample = Sample::new();
                sample.measure(&mut tree, |tree| {
                    black_box(tree.snapshot_with_dirty(&dirty).expect("snapshot"));
                });
                sample.report(&format!("{label}/snapshot-patch"));

                let mut commands_sample = Sample::new();
                commands_sample.measure(&mut (), |_| {
                    draw_commands(
                        &scene,
                        &dirty,
                        black_box(&mut engine),
                        SCALE,
                        &mut positions,
                        &mut commands,
                    );
                    black_box(commands.len());
                });
                commands_sample.report(&format!("{label}/commands-patch"));

                let mut paint_sample = Sample::new();
                paint_sample.measure(&mut (), |_| {
                    frame.paint(&scene, black_box(&mut engine), &dirty, SCALE);
                    black_box(frame.pixels().as_ptr());
                });
                paint_sample.report(&format!("{label}/paint-patch"));
            }
        }
    }
}

fn gpu() {
    let mut config = WindowConfig::default();
    config.settings.backend = Backend::Gpu;
    let mut headless = Headless::new(config, VIEWPORT).expect("headless GPU");
    for &nodes in &GPU_SIZES {
        let (widget, leaf_ids) = description(nodes, 1);
        let mut tree = WidgetTree::new(widget);
        headless.layout(&mut tree).expect("headless layout");
        headless
            .render(&mut tree, Duration::ZERO)
            .expect("full render");
        let _ = headless.take_stages();
        let id = leaf_ids[0];

        let mut full = vec![[Duration::ZERO; GPU_STAGES.len()]; GPU_SAMPLES];
        for sample in &mut full {
            headless
                .render(&mut tree, Duration::ZERO)
                .expect("full render");
            for (stage, duration) in headless.take_stages() {
                if let Some(index) = GPU_STAGES.iter().position(|&target| target == stage) {
                    sample[index] = duration;
                }
            }
        }

        let mut patch = vec![[Duration::ZERO; GPU_STAGES.len()]; GPU_SAMPLES];
        for (at, sample) in patch.iter_mut().enumerate() {
            tree.set_hovered(id, at % 2 == 0);
            assert!(
                headless
                    .render_if_dirty(&mut tree, Duration::ZERO)
                    .expect("incremental render")
            );
            for (stage, duration) in headless.take_stages() {
                if let Some(index) = GPU_STAGES.iter().position(|&target| target == stage) {
                    sample[index] = duration;
                }
            }
        }
        tree.set_hovered(id, false);

        for (mode, runs) in [("full", &full), ("patch", &patch)] {
            for (index, stage) in GPU_STAGES.iter().enumerate() {
                let mut times: Vec<_> = runs.iter().map(|sample| sample[index]).collect();
                times.sort();
                println!(
                    "scale/gpu/{nodes}/{mode}/{}: median {} us, p95 {} us",
                    stage.as_str(),
                    format_us(percentile(&times, 50)),
                    format_us(percentile(&times, 95))
                );
            }
        }
    }
}

fn main() {
    cpu();
    gpu();
}
