use std::time::{Duration, Instant};

use brul_gpu::effect::{EffectClock, Effects};
use brul_gui::{Dirty, Scene, Size, TextEngine, WidgetTree};

use crate::perf;
use crate::surface::{FrameContext, Renderer, Surface};
use crate::window::{Backend, WindowError};

const STAGE_COUNT: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Advance,
    Layout,
    Snapshot,
    GpuBuffers,
    Submit,
}

impl Stage {
    pub const COUNT: usize = STAGE_COUNT;
    pub const ALL: [Self; STAGE_COUNT] = [
        Self::Advance,
        Self::Layout,
        Self::Snapshot,
        Self::GpuBuffers,
        Self::Submit,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Advance => "advance",
            Self::Layout => "layout",
            Self::Snapshot => "snapshot",
            Self::GpuBuffers => "gpu_buffers",
            Self::Submit => "submit",
        }
    }
}

impl AsRef<str> for Stage {
    fn as_ref(&self) -> &'static str {
        self.as_str()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStages([Duration; STAGE_COUNT]);

impl FrameStages {
    pub fn get(&self, stage: Stage) -> Duration {
        self.0[stage as usize]
    }

    pub(crate) fn record(&mut self, stage: Stage, elapsed: Duration) {
        self.0[stage as usize] += elapsed;
    }
}

impl IntoIterator for FrameStages {
    type Item = (Stage, Duration);
    type IntoIter = std::iter::Zip<
        std::array::IntoIter<Stage, STAGE_COUNT>,
        std::array::IntoIter<Duration, STAGE_COUNT>,
    >;

    fn into_iter(self) -> Self::IntoIter {
        Stage::ALL.into_iter().zip(self.0)
    }
}

pub(crate) struct Mark<'a> {
    stages: Option<&'a mut FrameStages>,
    stage: Stage,
    started: Option<Instant>,
}

impl<'a> Mark<'a> {
    pub(crate) fn new(stages: Option<&'a mut FrameStages>, stage: Stage) -> Self {
        Self {
            started: stages.as_ref().map(|_| Instant::now()),
            stages,
            stage,
        }
    }
}

impl Drop for Mark<'_> {
    fn drop(&mut self) {
        if let (Some(stages), Some(started)) = (self.stages.as_deref_mut(), self.started) {
            stages.record(self.stage, started.elapsed());
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FramePolicy {
    Incremental,
    Forced,
}

pub(crate) struct FrameRequest<'a> {
    pub(crate) advance: Duration,
    pub(crate) clock: EffectClock,
    pub(crate) effects: &'a Effects,
    pub(crate) scale: f32,
    pub(crate) policy: FramePolicy,
}

pub(crate) struct Frame<'a> {
    pub(crate) snapshot: &'a Scene,
    pub(crate) paint: &'a Dirty,
    pub(crate) clock: EffectClock,
    pub(crate) effects: &'a Effects,
    pub(crate) scale: f32,
}

#[derive(Default)]
pub(crate) struct PresentState {
    presented: bool,
    frames: u32,
}

impl PresentState {
    pub(crate) fn presented(&self) -> bool {
        self.presented
    }

    pub(crate) fn frames(&self) -> u32 {
        self.frames
    }

    pub(crate) fn reset_presented(&mut self) {
        self.presented = false;
    }

    pub(crate) fn present(
        &mut self,
        frame: &Frame<'_>,
        surface: &dyn Surface,
        renderer: &mut Renderer,
        engine: &mut TextEngine,
        backend: Backend,
        stages: Option<&mut FrameStages>,
    ) -> Result<(), WindowError> {
        let context = FrameContext {
            clock: frame.clock,
            effects: frame.effects,
            scale: frame.scale,
        };
        let started = Instant::now();
        let presented = renderer.render(
            surface,
            frame.snapshot,
            engine,
            frame.paint,
            context,
            stages,
        )?;
        perf::raster(backend, started.elapsed());
        self.presented = presented;
        self.frames += 1;
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct FrameBuffers {
    pending: Dirty,
    paint: Dirty,
}

impl FrameBuffers {
    pub(crate) fn sync(
        &mut self,
        tree: &mut WidgetTree,
        engine: &mut TextEngine,
        surface: &dyn Surface,
        advance: Duration,
        mut stages: Option<&mut FrameStages>,
    ) -> Result<(), WindowError> {
        {
            let _mark = Mark::new(stages.as_deref_mut(), Stage::Advance);
            tree.advance(advance);
        }
        if !tree.has_layout() || tree.layout_dirty() {
            let _mark = Mark::new(stages, Stage::Layout);
            if tree.has_layout() {
                tree.relayout(engine).map_err(WindowError::Widgets)?;
            } else {
                let (width, height) = surface.size();
                tree.layout(
                    engine,
                    Size { width, height },
                    surface.scale_factor() as f32,
                )
                .map_err(WindowError::Widgets)?;
            }
        }
        tree.reshape_text(engine);
        tree.take_dirty_into(&mut self.pending);
        Ok(())
    }

    pub(crate) fn begin<'a>(
        &'a mut self,
        tree: &'a mut WidgetTree,
        engine: &mut TextEngine,
        surface: &dyn Surface,
        request: FrameRequest<'a>,
        mut stages: Option<&mut FrameStages>,
        presented: bool,
    ) -> Result<Option<Frame<'a>>, WindowError> {
        self.sync(
            tree,
            engine,
            surface,
            request.advance,
            stages.as_deref_mut(),
        )?;
        let animated = tree.animating();
        let rebuild = tree.snapshot_rebuild();
        let full = match request.policy {
            FramePolicy::Forced => true,
            FramePolicy::Incremental => rebuild || !presented,
        };
        let paint = if full {
            self.paint.set_all();
            &self.paint
        } else if self.pending.is_empty() {
            if animated {
                self.paint.set_clock();
                &self.paint
            } else {
                return Ok(None);
            }
        } else {
            std::mem::swap(&mut self.paint, &mut self.pending);
            self.pending.clear();
            &self.paint
        };
        let snapshot = {
            let _mark = Mark::new(stages, Stage::Snapshot);
            tree.snapshot_with_dirty(paint)
                .map_err(WindowError::Widgets)?
        };
        Ok(Some(Frame {
            snapshot,
            paint,
            clock: request.clock,
            effects: request.effects,
            scale: request.scale,
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use brul_gui::{Dimension, LayoutStyle, Size, Widget, WidgetId, WidgetTree};

    use super::Stage;
    use crate::headless::Headless;
    use crate::window::{Backend, WindowConfig};

    fn tree() -> WidgetTree {
        WidgetTree::new(Widget::column(vec![
            Widget::text("a")
                .with_layout(LayoutStyle {
                    width: Dimension::Px(20),
                    ..LayoutStyle::default()
                })
                .with_id(WidgetId::new(1)),
            Widget::row(Vec::new())
                .with_layout(LayoutStyle {
                    width: Dimension::Px(20),
                    height: Dimension::Px(20),
                    ..LayoutStyle::default()
                })
                .with_id(WidgetId::new(2)),
        ]))
    }

    fn headless() -> Headless {
        let mut config = WindowConfig::default();
        config.settings.backend = Backend::Gpu;
        Headless::new(
            config,
            Size {
                width: 128,
                height: 128,
            },
        )
        .expect("headless GPU")
    }

    #[test]
    fn stages_report_named_durations() {
        let mut stages = super::FrameStages::default();
        stages.record(Stage::Layout, Duration::from_micros(12));
        stages.record(Stage::Submit, Duration::from_micros(34));
        let reported: Vec<_> = stages.into_iter().collect();
        assert_eq!(reported.len(), Stage::COUNT);
        assert_eq!(reported[1], (Stage::Layout, Duration::from_micros(12)));
        assert_eq!(reported[4], (Stage::Submit, Duration::from_micros(34)));
        for (index, stage) in Stage::ALL.iter().enumerate() {
            assert_eq!(*stage as usize, index);
            assert!(!stage.as_ref().is_empty());
        }
    }

    #[test]
    fn visual_change_does_not_run_layout() {
        let mut headless = headless();
        let mut tree = tree();
        headless.render(&mut tree, Duration::ZERO).expect("render");
        headless.take_stages();

        tree.set_hovered(WidgetId::new(1), true);
        headless.sync(&mut tree, Duration::ZERO).expect("sync");
        assert!(!tree.layout_dirty());
        headless.render(&mut tree, Duration::ZERO).expect("render");
        assert_eq!(headless.take_stages().get(Stage::Layout), Duration::ZERO);
        assert!(
            tree.snapshot()
                .expect("snapshot")
                .item(WidgetId::new(1))
                .expect("node")
                .state
                .hovered
        );
    }

    #[test]
    fn geometry_change_runs_layout() {
        let mut headless = headless();
        let mut tree = tree();
        headless.render(&mut tree, Duration::ZERO).expect("render");
        headless.take_stages();
        let before = tree
            .snapshot()
            .expect("snapshot")
            .item(WidgetId::new(2))
            .expect("node")
            .y;

        tree.set_text(
            WidgetId::new(1),
            "a long line that wraps inside twenty pixels".into(),
        );
        headless.sync(&mut tree, Duration::ZERO).expect("sync");
        assert!(!tree.layout_dirty());
        assert!(headless.take_stages().get(Stage::Layout) > Duration::ZERO);
        assert!(
            tree.snapshot()
                .expect("snapshot")
                .item(WidgetId::new(2))
                .expect("node")
                .y
                > before
        );
        headless.render(&mut tree, Duration::ZERO).expect("render");
        assert_eq!(headless.take_stages().get(Stage::Layout), Duration::ZERO);
    }

    #[test]
    fn render_times_layout_when_dirty() {
        let mut headless = headless();
        let mut tree = tree();
        headless.render(&mut tree, Duration::ZERO).expect("render");
        headless.take_stages();
        tree.set_text(
            WidgetId::new(1),
            "a long line that wraps inside twenty pixels".into(),
        );
        headless.render(&mut tree, Duration::ZERO).expect("render");
        assert!(headless.take_stages().get(Stage::Layout) > Duration::ZERO);
        assert!(!tree.layout_dirty());
    }
}
