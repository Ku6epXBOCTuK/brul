use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::hint::black_box;

use brul_gui::{
    BorderColors, BorderMode, BorderWidths, Color, Dimension, Dirty, Display, Frame as SoftFrame,
    LayoutStyle, Size, StyleSet, StyleState, TextEngine, TrackSize, Widget, WidgetId, WidgetStyle,
    WidgetStylePatch, WidgetTree,
};

use crate::gpu_frame::FrameCache;

struct CountingAllocator;

std::thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static COUNTS: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.try_with(Cell::get).unwrap_or(false) {
            bump();
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if COUNTING.try_with(Cell::get).unwrap_or(false) {
            bump();
        }
        unsafe { System.realloc(pointer, layout, size) }
    }
}

fn bump() {
    let _ = COUNTS.try_with(|counts| {
        let (allocs, reallocs) = counts.get();
        counts.set((allocs + 1, reallocs));
    });
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn measure<R>(f: impl FnOnce() -> R) -> (R, (usize, usize)) {
    COUNTS
        .try_with(|counts| counts.set((0, 0)))
        .expect("allocation counts");
    COUNTING
        .try_with(|counting| counting.set(true))
        .expect("allocation counter");
    let result = f();
    COUNTING
        .try_with(|counting| counting.set(false))
        .expect("allocation counter");
    let counts = COUNTS.try_with(Cell::get).expect("allocation counts");
    (result, counts)
}

fn grid_tree() -> WidgetTree {
    let cell = |id: u32| {
        Widget::text("x")
            .with_id(WidgetId::new(id))
            .with_layout(LayoutStyle {
                width: Dimension::Px(20),
                height: Dimension::Px(20),
                ..LayoutStyle::default()
            })
            .with_styles(StyleSet::new(WidgetStyle::default()).with(
                StyleState::Hovered,
                WidgetStylePatch {
                    opacity: Some(0.5),
                    ..WidgetStylePatch::default()
                },
            ))
    };
    let root = Widget::row(vec![cell(1), cell(2)])
        .with_id(WidgetId::new(99))
        .with_border_mode(BorderMode::GridLines)
        .with_layout(LayoutStyle {
            display: Display::Grid,
            grid_template_columns: vec![TrackSize::Px(20.0); 2],
            grid_template_rows: vec![TrackSize::Px(20.0)],
            grid_line_width: 1,
            border_width: BorderWidths::all(1),
            width: Dimension::Px(40),
            height: Dimension::Px(20),
            ..LayoutStyle::default()
        })
        .with_styles(
            StyleSet::new(WidgetStyle {
                border: BorderColors::all(Color::rgb(84, 105, 140)),
                grid_line_color: Color::rgb(120, 160, 200),
                ..WidgetStyle::default()
            })
            .with(
                StyleState::Hovered,
                WidgetStylePatch {
                    grid_line_color: Some(Color::rgb(255, 200, 50)),
                    ..WidgetStylePatch::default()
                },
            ),
        );
    WidgetTree::new(root)
}

struct Harness {
    tree: WidgetTree,
    engine: TextEngine,
    cache: FrameCache,
    soft: SoftFrame,
    pending: Dirty,
    paint: Dirty,
}

impl Harness {
    fn new() -> Self {
        let mut tree = grid_tree();
        let mut engine = TextEngine::new();
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 20,
            },
            1.0,
        )
        .expect("layout");
        let mut harness = Self {
            tree,
            engine,
            cache: FrameCache::default(),
            soft: SoftFrame::new(40, 20),
            pending: Dirty::default(),
            paint: Dirty::default(),
        };
        harness.hover(1, true);
        harness.render();
        harness.hover(1, false);
        harness.hover(2, true);
        harness.render();
        harness.hover(2, false);
        harness.render();
        harness
    }

    fn hover(&mut self, id: u32, hovered: bool) {
        self.tree.set_hovered(WidgetId::new(id), hovered);
    }

    fn render(&mut self) {
        self.tree.take_dirty_into(&mut self.pending);
        std::mem::swap(&mut self.paint, &mut self.pending);
        self.pending.clear();
        self.tree.reshape_text(&mut self.engine);
        let scene = self
            .tree
            .snapshot_with_dirty(&self.paint)
            .expect("snapshot");
        black_box(self.cache.update(scene, &mut self.engine, &self.paint, 1.0));
        self.soft.paint(scene, &mut self.engine, &self.paint, 1.0);
    }
}

#[test]
fn warmed_hover_frames_allocate_nothing_in_brul_stages() {
    let mut harness = Harness::new();
    for round in 0..8 {
        let hovered = 1 + round % 2;
        let (_, (allocs, reallocs)) = measure(|| {
            harness.hover(1, hovered == 1);
            harness.hover(2, hovered == 2);
            harness.render();
        });
        assert_eq!((allocs, reallocs), (0, 0), "hover frame {round} allocated");
    }
}

#[test]
#[ignore = "requires a hardware GPU adapter; reports the wgpu allocation floor"]
fn gpu_hover_frame_allocation_floor() {
    use std::time::Duration;

    use crate::headless::Headless;
    use crate::window::{Backend, WindowConfig};

    let mut config = WindowConfig::default();
    config.settings.backend = Backend::Gpu;
    let mut headless = Headless::new(
        config,
        Size {
            width: 40,
            height: 20,
        },
    )
    .expect("hardware GPU adapter");
    let mut tree = grid_tree();
    headless.layout(&mut tree).expect("layout");
    headless.render(&mut tree, Duration::ZERO).expect("warmup");
    for round in 0..8 {
        tree.set_hovered(WidgetId::new(1), round % 2 == 0);
        tree.set_hovered(WidgetId::new(2), round % 2 == 1);
        let (_, (allocs, reallocs)) = measure(|| {
            headless
                .render_if_dirty(&mut tree, Duration::ZERO)
                .expect("frame");
        });
        eprintln!("gpu hover frame {round}: allocs {allocs}, reallocs {reallocs}");
    }
}
