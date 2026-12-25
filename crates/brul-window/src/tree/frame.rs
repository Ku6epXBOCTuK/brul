use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use brul_gpu::effect::EffectClock;
use brul_gui::{Dirty, Size, WidgetTree};
use log::{debug, info, trace, warn};

use crate::surface::{FrameContext, Surface};
use crate::window::{ColorScheme, WindowError};

use super::{Step, TreeApp};

impl<E> TreeApp<E>
where
    E: From<WindowError> + std::fmt::Display + 'static,
{
    pub(super) fn change_theme(&mut self, surface: &dyn Surface, scheme: ColorScheme) -> Step {
        let Some(build) = self.build.as_mut() else {
            return Step::Continue;
        };
        info!("system theme changed: {scheme:?}");
        self.tree = build(scheme);
        self.resize_to_surface(surface)
    }

    pub(crate) fn replace_tree(&mut self, tree: Rc<RefCell<WidgetTree>>) -> Step {
        debug!("replacing the widget tree");
        self.tree = tree;
        match self.window.clone() {
            Some(window) => self.resize_to_surface(&window),
            None => Step::Continue,
        }
    }

    pub(super) fn resize_to_surface(&mut self, surface: &dyn Surface) -> Step {
        let (width, height) = surface.size();
        self.resize(surface, width, height)
    }

    pub(super) fn resize(&mut self, surface: &dyn Surface, width: u32, height: u32) -> Step {
        if width == 0 || height == 0 {
            return Step::Continue;
        }
        debug!("window resized: width={width}, height={height}");
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.resize(width, height);
        }
        let layout = match self.engine.as_mut() {
            Some(engine) => self.tree.borrow_mut().layout(
                engine,
                Size { width, height },
                surface.scale_factor() as f32,
            ),
            None => Ok(()),
        };
        if let Err(error) = layout {
            return self.fail(WindowError::Widgets(error).into());
        }
        self.presented = false;
        self.redraw_pending = true;
        Step::Continue
    }

    pub(crate) fn frame(&mut self, surface: &dyn Surface) -> Step {
        if let Some(window) = self.window.clone() {
            self.sync_ime(window.as_ref());
        }
        match self.render_frame(surface) {
            Ok(()) => Step::Continue,
            Err(error) => self.fail(error.into()),
        }
    }

    pub(crate) fn frame_pending(&mut self) -> Step {
        let Some(window) = self.window.clone() else {
            return Step::Continue;
        };
        #[cfg(debug_assertions)]
        if self.exit_pending {
            return Step::Exit;
        }
        self.render_pending(&window)
    }

    pub(crate) fn render_pending(&mut self, surface: &dyn Surface) -> Step {
        if !self.redraw_pending {
            return Step::Continue;
        }
        self.redraw_pending = false;
        self.frame(surface)
    }

    pub(super) fn render_frame(&mut self, surface: &dyn Surface) -> Result<(), crate::WindowError> {
        trace!("rendering a frame");
        let (delta, now) = match self.fixed_step {
            Some(step) => (
                step,
                self.base + Duration::from_secs_f32(self.elapsed + step.as_secs_f32()),
            ),
            None => {
                let now = Instant::now();
                (now.saturating_duration_since(self.tick), now)
            }
        };
        self.tick = now;
        self.elapsed += delta.as_secs_f32();
        let clock = EffectClock { time: self.elapsed };
        self.tree.borrow_mut().advance(delta);
        if self.tree.borrow().layout_dirty()
            && let Some(engine) = self.engine.as_mut()
        {
            if self.tree.borrow().has_layout() {
                self.tree.borrow_mut().relayout(engine)?;
            } else {
                let (width, height) = surface.size();
                self.tree.borrow_mut().layout(
                    engine,
                    Size { width, height },
                    surface.scale_factor() as f32,
                )?;
            }
        }
        let animated = self.tree.borrow().animating();
        let (dirty, rebuild) = {
            let mut tree = self.tree.borrow_mut();
            (tree.take_dirty(), tree.snapshot_dirty())
        };
        let Some(renderer) = self.renderer.as_mut() else {
            return Ok(());
        };
        let Some(engine) = self.engine.as_mut() else {
            return Ok(());
        };
        let effects = self.config.effects;
        #[cfg(debug_assertions)]
        let capture_due = self
            .captures
            .iter()
            .any(|capture| self.frames + 1 >= capture.at_frame);
        #[cfg(debug_assertions)]
        let capture_pending = !self.captures.is_empty();
        #[cfg(not(debug_assertions))]
        let capture_pending = false;

        if rebuild
            || !dirty.is_empty()
            || animated
            || !self.presented
            || crate::perf::measuring()
            || capture_pending
        {
            let mut tree = self.tree.borrow_mut();
            let snapshot = tree.snapshot()?;
            self.platform.sync(snapshot, surface.scale_factor())?;
            let full = rebuild
                || !self.presented
                || animated
                || crate::perf::measuring()
                || capture_pending;
            let paint = if full { Dirty::all() } else { dirty };
            let context = FrameContext {
                clock,
                effects: &effects,
                scale: surface.scale_factor() as f32,
            };
            #[cfg(debug_assertions)]
            if capture_due {
                renderer.arm_capture();
            }
            let started = Instant::now();
            self.presented = renderer.render(surface, snapshot, engine, &paint, context);
            crate::perf::raster(self.config.settings.backend, started.elapsed());
            self.frames += 1;
            #[cfg(debug_assertions)]
            if !self.captures.is_empty() {
                let mut due = Vec::new();
                self.captures.retain(|capture| {
                    if self.frames >= capture.at_frame {
                        due.push(super::PendingCapture {
                            label: capture.label.clone(),
                            at_frame: capture.at_frame,
                        });
                        false
                    } else {
                        true
                    }
                });
                if !due.is_empty() {
                    let (width, height) = surface.size();
                    for capture in due {
                        let Some(frame) = renderer.capture_frame(width, height) else {
                            continue;
                        };
                        let path = crate::capture::save(
                            &capture.label,
                            &mut self.capture_index,
                            frame,
                            &self.capture_saved,
                        )?;
                        info!(
                            "screenshot saved: path={}, label={}",
                            path.display(),
                            capture.label
                        );
                    }
                }
                if self.captures.is_empty() {
                    self.exit_pending = true;
                }
            }
            if !self.dumped
                && self.frames >= 60
                && let Some(path) = crate::perf::dump_path()
                && let Some(pixels) = renderer.capture()
            {
                self.dumped = true;
                if let Err(error) = std::fs::write(path, pixels) {
                    warn!("frame dump failed: {error:?}");
                }
            }
        }
        let (width, height) = surface.size();
        crate::perf::startup(
            self.config.settings.backend,
            surface.scale_factor(),
            width,
            height,
        );
        if !self.revealed {
            self.revealed = true;
            surface.set_visible(self.config.settings.visible);
            crate::perf::first_frame();
        }
        Ok(())
    }
}
