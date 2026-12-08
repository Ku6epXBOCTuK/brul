use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use brul_gui::{PlatformViewId, SnapshotContent, WidgetSnapshot};
use raw_window_handle::{HasWindowHandle, WindowHandle};
use thiserror::Error;

use crate::window::WindowError;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum PlatformCause {
    #[error("web view: {0}")]
    WebView(String),
    #[error("{0}")]
    Other(String),
}

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum PlatformError {
    #[error("platform view {operation}: {cause}")]
    Op {
        operation: &'static str,
        #[source]
        cause: PlatformCause,
    },
    #[error("platform view {0:?} is missing")]
    Missing(PlatformViewId),
}

impl PlatformError {
    pub fn op(operation: &'static str, cause: impl fmt::Display) -> Self {
        Self::Op {
            operation,
            cause: PlatformCause::Other(cause.to_string()),
        }
    }

    pub fn webview(operation: &'static str, cause: impl fmt::Display) -> Self {
        Self::Op {
            operation,
            cause: PlatformCause::WebView(cause.to_string()),
        }
    }
}

pub type PlatformResult<T = ()> = Result<T, PlatformError>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlatformViewBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlatformViewTarget<'a> {
    pub id: PlatformViewId,
    pub source: &'a str,
    pub bounds: PlatformViewBounds,
    pub visible: bool,
}

pub trait PlatformViewBackend {
    fn apply(&mut self, targets: &[PlatformViewTarget<'_>], scale: f64) -> PlatformResult;
    fn set_focus(&mut self, id: Option<PlatformViewId>) -> PlatformResult;
}

pub trait PlatformViewDriver {
    fn create(&mut self, target: &PlatformViewTarget<'_>, scale: f64) -> PlatformResult;
    fn set_source(&mut self, id: PlatformViewId, source: &str) -> PlatformResult;
    fn set_bounds(
        &mut self,
        id: PlatformViewId,
        bounds: PlatformViewBounds,
        scale: f64,
    ) -> PlatformResult;
    fn set_visible(&mut self, id: PlatformViewId, visible: bool) -> PlatformResult;
    fn remove(&mut self, id: PlatformViewId) -> PlatformResult;
    fn focus(&mut self, id: PlatformViewId) -> PlatformResult;
    fn blur(&mut self) -> PlatformResult;
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    source: String,
    bounds: PlatformViewBounds,
    scale_bits: u64,
    visible: bool,
}

impl Entry {
    fn from_target(target: &PlatformViewTarget<'_>, scale: f64) -> Self {
        Self {
            source: target.source.to_owned(),
            bounds: target.bounds,
            scale_bits: scale.to_bits(),
            visible: target.visible,
        }
    }
}

#[derive(Default)]
pub struct PlatformViewState {
    entries: HashMap<PlatformViewId, Entry>,
    focused: Option<PlatformViewId>,
}

impl PlatformViewState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn contains(&self, id: PlatformViewId) -> bool {
        self.entries.contains_key(&id)
    }

    pub fn focused(&self) -> Option<PlatformViewId> {
        self.focused
    }

    pub fn reconcile(
        &mut self,
        targets: &[PlatformViewTarget<'_>],
        scale: f64,
        driver: &mut impl PlatformViewDriver,
    ) -> PlatformResult {
        let current: HashSet<PlatformViewId> = targets.iter().map(|target| target.id).collect();
        let removed = self
            .entries
            .keys()
            .copied()
            .filter(|id| !current.contains(id))
            .collect::<Vec<_>>();
        for id in removed {
            if self.focused == Some(id) {
                driver.blur()?;
                self.focused = None;
            }
            driver.remove(id)?;
            self.entries.remove(&id);
        }

        for target in targets {
            match self.entries.get(&target.id) {
                Some(entry) => {
                    if entry.source != target.source {
                        driver.set_source(target.id, target.source)?;
                        self.entries
                            .get_mut(&target.id)
                            .expect("entry exists")
                            .source = target.source.to_owned();
                    }
                    let entry = self.entries.get(&target.id).expect("entry exists");
                    if entry.bounds != target.bounds || entry.scale_bits != scale.to_bits() {
                        driver.set_bounds(target.id, target.bounds, scale)?;
                        let entry = self.entries.get_mut(&target.id).expect("entry exists");
                        entry.bounds = target.bounds;
                        entry.scale_bits = scale.to_bits();
                    }
                    let entry = self.entries.get(&target.id).expect("entry exists");
                    if entry.visible != target.visible {
                        driver.set_visible(target.id, target.visible)?;
                        self.entries
                            .get_mut(&target.id)
                            .expect("entry exists")
                            .visible = target.visible;
                    }
                }
                None => {
                    driver.create(target, scale)?;
                    if !target.visible {
                        driver.set_visible(target.id, false)?;
                    }
                    self.entries
                        .insert(target.id, Entry::from_target(target, scale));
                }
            }
        }
        Ok(())
    }

    pub fn set_focus(
        &mut self,
        id: Option<PlatformViewId>,
        driver: &mut impl PlatformViewDriver,
    ) -> PlatformResult {
        match id {
            Some(id) => {
                if !self.entries.contains_key(&id) {
                    return Err(PlatformError::Missing(id));
                }
                if self.focused == Some(id) {
                    return Ok(());
                }
                driver.focus(id)?;
                self.focused = Some(id);
                Ok(())
            }
            None => {
                if self.focused.is_some() {
                    driver.blur()?;
                    self.focused = None;
                }
                Ok(())
            }
        }
    }
}

pub struct StatefulPlatformBackend<D> {
    state: PlatformViewState,
    driver: D,
}

impl<D> StatefulPlatformBackend<D> {
    pub fn new(driver: D) -> Self {
        Self {
            state: PlatformViewState::new(),
            driver,
        }
    }

    pub fn state(&self) -> &PlatformViewState {
        &self.state
    }

    pub fn driver(&self) -> &D {
        &self.driver
    }

    pub fn driver_mut(&mut self) -> &mut D {
        &mut self.driver
    }
}

impl<D: PlatformViewDriver> PlatformViewBackend for StatefulPlatformBackend<D> {
    fn apply(&mut self, targets: &[PlatformViewTarget<'_>], scale: f64) -> PlatformResult {
        self.state.reconcile(targets, scale, &mut self.driver)
    }

    fn set_focus(&mut self, id: Option<PlatformViewId>) -> PlatformResult {
        self.state.set_focus(id, &mut self.driver)
    }
}

pub type PlatformMessageHandler = Arc<dyn Fn(PlatformViewId, String) + Send + Sync + 'static>;

pub struct PlatformWindow<'a> {
    handle: WindowHandle<'a>,
}

impl<'a> PlatformWindow<'a> {
    pub fn new(handle: WindowHandle<'a>) -> Self {
        Self { handle }
    }

    pub fn handle(&self) -> WindowHandle<'_> {
        self.handle
    }
}

impl HasWindowHandle for PlatformWindow<'_> {
    fn window_handle(&self) -> Result<WindowHandle<'_>, raw_window_handle::HandleError> {
        Ok(self.handle)
    }
}

pub trait PlatformBackendFactory {
    fn create(
        &self,
        window: &PlatformWindow<'_>,
        messages: PlatformMessageHandler,
    ) -> PlatformResult<Box<dyn PlatformViewBackend>>;
}

#[derive(Clone)]
pub struct PlatformSpec {
    pub factory: Arc<dyn PlatformBackendFactory>,
    pub messages: PlatformMessageHandler,
}

struct NoopBackend;

impl PlatformViewBackend for NoopBackend {
    fn apply(&mut self, _: &[PlatformViewTarget<'_>], _: f64) -> PlatformResult {
        Ok(())
    }

    fn set_focus(&mut self, _: Option<PlatformViewId>) -> PlatformResult {
        Ok(())
    }
}

pub struct NoopPlatformBackendFactory;

impl PlatformBackendFactory for NoopPlatformBackendFactory {
    fn create(
        &self,
        _: &PlatformWindow<'_>,
        _: PlatformMessageHandler,
    ) -> PlatformResult<Box<dyn PlatformViewBackend>> {
        Ok(Box::new(NoopBackend))
    }
}

pub(crate) struct PlatformViews {
    backend: Box<dyn PlatformViewBackend>,
}

impl Default for PlatformViews {
    fn default() -> Self {
        Self::new(Box::new(NoopBackend))
    }
}

impl PlatformViews {
    pub(crate) fn new(backend: Box<dyn PlatformViewBackend>) -> Self {
        Self { backend }
    }

    pub(crate) fn set_backend(&mut self, backend: Box<dyn PlatformViewBackend>) {
        self.backend = backend;
    }

    pub(crate) fn set_focus(&mut self, id: Option<PlatformViewId>) -> PlatformResult {
        self.backend.set_focus(id)
    }

    pub(crate) fn sync(
        &mut self,
        snapshot: &WidgetSnapshot,
        scale: f64,
    ) -> Result<(), WindowError> {
        let targets = snapshot
            .nodes
            .iter()
            .filter_map(|node| {
                let SnapshotContent::PlatformView { spec } = &node.content else {
                    return None;
                };
                let bounds = PlatformViewBounds {
                    x: node.x,
                    y: node.y,
                    width: node.width,
                    height: node.height,
                };
                Some(PlatformViewTarget {
                    id: spec.id,
                    source: spec.source.as_str(),
                    bounds,
                    visible: node.state.visible && bounds.width > 0 && bounds.height > 0,
                })
            })
            .collect::<Vec<_>>();
        self.backend.apply(&targets, scale)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brul_gui::{
        Dimension, LayoutStyle, PlatformViewId, Size, StateId, TextEngine, Widget, WidgetTree,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Debug, PartialEq)]
    enum Call {
        Apply(Vec<(PlatformViewId, String, PlatformViewBounds, bool)>, u32),
        Focus(Option<PlatformViewId>),
    }

    #[derive(Default)]
    struct RecordingBackend {
        calls: Rc<RefCell<Vec<Call>>>,
    }

    impl PlatformViewBackend for RecordingBackend {
        fn apply(&mut self, targets: &[PlatformViewTarget<'_>], scale: f64) -> PlatformResult {
            self.calls.borrow_mut().push(Call::Apply(
                targets
                    .iter()
                    .map(|target| {
                        (
                            target.id,
                            target.source.to_owned(),
                            target.bounds,
                            target.visible,
                        )
                    })
                    .collect(),
                scale as u32,
            ));
            Ok(())
        }

        fn set_focus(&mut self, id: Option<PlatformViewId>) -> PlatformResult {
            self.calls.borrow_mut().push(Call::Focus(id));
            Ok(())
        }
    }

    fn snapshot(source: &str, width: u32) -> WidgetSnapshot {
        let mut engine = TextEngine::new();
        let mut tree = WidgetTree::new(
            Widget::platform_view(PlatformViewId::new(StateId::source("test", "view")), source)
                .with_layout(LayoutStyle {
                    width: Dimension::Px(width),
                    height: Dimension::Px(8),
                    ..LayoutStyle::default()
                }),
        );
        tree.layout(
            &mut engine,
            Size {
                width: 40,
                height: 40,
            },
            2.0,
        )
        .expect("layout");
        tree.snapshot().expect("snapshot").clone()
    }

    #[test]
    fn sync_passes_the_full_desired_set() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut views = PlatformViews::new(Box::new(RecordingBackend {
            calls: Rc::clone(&calls),
        }));
        views.sync(&snapshot("about:blank", 10), 2.0).expect("sync");
        views.sync(&snapshot("about:blank", 12), 2.0).expect("sync");
        let calls = calls.borrow();
        assert_eq!(calls.len(), 2);
        assert_eq!(
            calls[1],
            Call::Apply(
                vec![(
                    PlatformViewId::new(StateId::source("test", "view")),
                    "about:blank".to_owned(),
                    PlatformViewBounds {
                        x: 0,
                        y: 0,
                        width: 12,
                        height: 8,
                    },
                    true,
                )],
                2,
            )
        );
    }

    #[derive(Clone, Debug, PartialEq)]
    enum DriverCall {
        Create(PlatformViewId, String),
        Bounds(PlatformViewId, PlatformViewBounds, u32),
        Source(PlatformViewId, String),
        Visible(PlatformViewId, bool),
        Focus(PlatformViewId),
        Blur,
        Remove(PlatformViewId),
    }

    #[derive(Default)]
    struct RecordingDriver {
        calls: Rc<RefCell<Vec<DriverCall>>>,
        fail: Rc<RefCell<Option<DriverCall>>>,
    }

    impl RecordingDriver {
        fn check(&self, call: &DriverCall) -> PlatformResult {
            let fail = self.fail.borrow();
            if fail.as_ref() == Some(call) {
                return Err(PlatformError::op("test", std::io::Error::other("boom")));
            }
            Ok(())
        }
    }

    impl PlatformViewDriver for RecordingDriver {
        fn create(&mut self, target: &PlatformViewTarget<'_>, _: f64) -> PlatformResult {
            let call = DriverCall::Create(target.id, target.source.to_owned());
            self.check(&call)?;
            self.calls.borrow_mut().push(call);
            Ok(())
        }
        fn set_bounds(
            &mut self,
            id: PlatformViewId,
            bounds: PlatformViewBounds,
            scale: f64,
        ) -> PlatformResult {
            let call = DriverCall::Bounds(id, bounds, scale as u32);
            self.check(&call)?;
            self.calls.borrow_mut().push(call);
            Ok(())
        }
        fn set_source(&mut self, id: PlatformViewId, source: &str) -> PlatformResult {
            let call = DriverCall::Source(id, source.to_owned());
            self.check(&call)?;
            self.calls.borrow_mut().push(call);
            Ok(())
        }
        fn set_visible(&mut self, id: PlatformViewId, visible: bool) -> PlatformResult {
            let call = DriverCall::Visible(id, visible);
            self.check(&call)?;
            self.calls.borrow_mut().push(call);
            Ok(())
        }
        fn focus(&mut self, id: PlatformViewId) -> PlatformResult {
            let call = DriverCall::Focus(id);
            self.check(&call)?;
            self.calls.borrow_mut().push(call);
            Ok(())
        }
        fn blur(&mut self) -> PlatformResult {
            let call = DriverCall::Blur;
            self.check(&call)?;
            self.calls.borrow_mut().push(call);
            Ok(())
        }
        fn remove(&mut self, id: PlatformViewId) -> PlatformResult {
            let call = DriverCall::Remove(id);
            self.check(&call)?;
            self.calls.borrow_mut().push(call);
            Ok(())
        }
    }

    fn target(
        id: PlatformViewId,
        source: &str,
        width: u32,
        visible: bool,
    ) -> PlatformViewTarget<'_> {
        PlatformViewTarget {
            id,
            source,
            bounds: PlatformViewBounds {
                x: 0,
                y: 0,
                width,
                height: 8,
            },
            visible,
        }
    }

    #[test]
    fn stateful_backend_reconciles_create_update_and_remove() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let fail = Rc::new(RefCell::new(None));
        let mut backend = StatefulPlatformBackend::new(RecordingDriver {
            calls: Rc::clone(&calls),
            fail,
        });
        let id = PlatformViewId::new(StateId::source("test", "view"));
        backend
            .apply(&[target(id, "about:blank", 10, true)], 2.0)
            .expect("create");
        backend
            .apply(&[target(id, "about:blank", 10, true)], 2.0)
            .expect("no-op");
        backend
            .apply(&[target(id, "about:blank", 12, true)], 2.0)
            .expect("bounds");
        backend
            .apply(&[target(id, "other", 12, true)], 2.0)
            .expect("source");
        backend.apply(&[], 2.0).expect("remove");
        assert_eq!(
            calls.borrow().as_slice(),
            &[
                DriverCall::Create(id, "about:blank".to_owned()),
                DriverCall::Bounds(
                    id,
                    PlatformViewBounds {
                        x: 0,
                        y: 0,
                        width: 12,
                        height: 8,
                    },
                    2,
                ),
                DriverCall::Source(id, "other".to_owned()),
                DriverCall::Remove(id),
            ]
        );
    }

    #[test]
    fn a_failed_apply_does_not_commit_the_failed_change() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let fail = Rc::new(RefCell::new(None));
        let mut backend = StatefulPlatformBackend::new(RecordingDriver {
            calls: Rc::clone(&calls),
            fail: Rc::clone(&fail),
        });
        let id = PlatformViewId::new(StateId::source("test", "view"));
        backend
            .apply(&[target(id, "about:blank", 10, true)], 2.0)
            .expect("create");
        calls.borrow_mut().clear();
        fail.replace(Some(DriverCall::Bounds(
            id,
            PlatformViewBounds {
                x: 0,
                y: 0,
                width: 12,
                height: 8,
            },
            2,
        )));
        assert!(
            backend
                .apply(&[target(id, "about:blank", 12, true)], 2.0)
                .is_err()
        );
        fail.replace(None);
        calls.borrow_mut().clear();
        backend
            .apply(&[target(id, "about:blank", 12, true)], 2.0)
            .expect("retry");
        assert_eq!(
            calls.borrow().as_slice(),
            &[DriverCall::Bounds(
                id,
                PlatformViewBounds {
                    x: 0,
                    y: 0,
                    width: 12,
                    height: 8,
                },
                2,
            )]
        );
    }

    #[test]
    fn focus_is_owned_by_backend_state() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let fail = Rc::new(RefCell::new(None));
        let mut backend = StatefulPlatformBackend::new(RecordingDriver {
            calls: Rc::clone(&calls),
            fail: Rc::clone(&fail),
        });
        let id = PlatformViewId::new(StateId::source("test", "view"));
        backend
            .apply(&[target(id, "about:blank", 10, true)], 2.0)
            .expect("create");
        calls.borrow_mut().clear();
        backend.set_focus(Some(id)).expect("focus");
        backend.set_focus(Some(id)).expect("dedupe");
        backend.set_focus(None).expect("blur");
        backend.set_focus(None).expect("dedupe blur");
        assert_eq!(
            calls.borrow().as_slice(),
            &[DriverCall::Focus(id), DriverCall::Blur]
        );

        fail.replace(Some(DriverCall::Blur));
        backend.set_focus(Some(id)).expect("focus again");
        assert!(backend.set_focus(None).is_err());
        assert_eq!(backend.state().focused(), Some(id));
        fail.replace(None);
        backend.set_focus(None).expect("blur after failure");
        assert_eq!(backend.state().focused(), None);
    }

    #[test]
    fn removing_a_focused_view_blurs_before_remove() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut backend = StatefulPlatformBackend::new(RecordingDriver {
            calls: Rc::clone(&calls),
            fail: Rc::new(RefCell::new(None)),
        });
        let id = PlatformViewId::new(StateId::source("test", "view"));
        backend
            .apply(&[target(id, "about:blank", 10, true)], 2.0)
            .expect("create");
        backend.set_focus(Some(id)).expect("focus");
        calls.borrow_mut().clear();
        backend.apply(&[], 2.0).expect("remove");
        assert_eq!(
            calls.borrow().as_slice(),
            &[DriverCall::Blur, DriverCall::Remove(id)]
        );
    }
}
