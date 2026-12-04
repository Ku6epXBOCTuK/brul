use std::cell::RefCell;
use std::ops::{BitOr, Range};
use std::rc::Rc;

use brul_event::{EventSet, RawEventSet};
use brul_gui::{
    CanvasPainter, EditBuffer, EditError, EventTarget, RawUiEvent, UiEvent, WidgetId, WidgetTree,
};
use brul_script::{Component, Dyn, Error as ScriptError};

use super::{CapabilityContext, ComponentHandle, StateId, ViewError};

pub type Param = fn(&mut Component) -> Result<Dyn, ScriptError>;
pub type Apply = fn(&CapabilityContext, &[Dyn]) -> Result<(), ViewError>;
pub type EventHook = fn(&CapabilityContext, &UiEvent) -> Dispatch;
pub type RawEventHook = fn(&CapabilityContext, &RawUiEvent) -> Dispatch;
pub type CleanupHook = fn(&CapabilityContext);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Dispatch {
    handled: bool,
    stop_capabilities: bool,
    stop_scripts: bool,
}

impl Dispatch {
    pub const CONTINUE: Self = Self {
        handled: false,
        stop_capabilities: false,
        stop_scripts: false,
    };

    pub fn handled() -> Self {
        Self {
            handled: true,
            ..Self::CONTINUE
        }
    }

    pub fn stop_capabilities() -> Self {
        Self {
            stop_capabilities: true,
            ..Self::CONTINUE
        }
    }

    pub fn stop_scripts() -> Self {
        Self {
            stop_scripts: true,
            ..Self::CONTINUE
        }
    }

    pub fn stop() -> Self {
        Self {
            handled: true,
            stop_capabilities: true,
            stop_scripts: true,
        }
    }

    pub fn and_handled(mut self) -> Self {
        self.handled = true;
        self
    }

    pub fn and_stop_capabilities(mut self) -> Self {
        self.stop_capabilities = true;
        self
    }

    pub fn and_stop_scripts(mut self) -> Self {
        self.stop_scripts = true;
        self
    }

    pub fn is_handled(self) -> bool {
        self.handled
    }

    pub fn stops_capabilities(self) -> bool {
        self.stop_capabilities
    }

    pub fn stops_scripts(self) -> bool {
        self.stop_scripts
    }
}

impl BitOr for Dispatch {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self {
            handled: self.handled || rhs.handled,
            stop_capabilities: self.stop_capabilities || rhs.stop_capabilities,
            stop_scripts: self.stop_scripts || rhs.stop_scripts,
        }
    }
}

pub trait IntoDispatch {
    fn into_dispatch(self) -> Dispatch;
}

impl IntoDispatch for Dispatch {
    fn into_dispatch(self) -> Dispatch {
        self
    }
}

impl IntoDispatch for bool {
    fn into_dispatch(self) -> Dispatch {
        if self {
            Dispatch::stop()
        } else {
            Dispatch::CONTINUE
        }
    }
}

#[derive(Clone, Copy)]
pub struct Attachment {
    pub events: EventSet,
    pub raw_events: RawEventSet,
    pub apply: Apply,
    pub event: EventHook,
    pub raw_event: RawEventHook,
    pub cleanup: CleanupHook,
}

#[derive(Clone)]
pub struct Hooks {
    pub target: EventTarget,
    pub state: StateId,
    pub component: ComponentHandle,
    pub params: Vec<Param>,
    pub apply: Apply,
    pub event: EventHook,
    pub raw_event: RawEventHook,
    pub cleanup: CleanupHook,
    pub events: EventSet,
    pub raw_events: RawEventSet,
}

pub fn apply(context: &CapabilityContext, params: &[Param], apply: Apply) -> Result<(), ViewError> {
    let mut values = Vec::with_capacity(params.len());
    for param in params {
        values.push(param(&mut context.component().borrow_mut())?);
    }
    apply(context, &values)
}

pub struct PainterGuard {
    tree: Rc<RefCell<WidgetTree>>,
    id: WidgetId,
    token: u64,
}

impl Drop for PainterGuard {
    fn drop(&mut self) {
        self.tree
            .borrow_mut()
            .remove_painter_token(self.id, self.token);
    }
}

pub struct Element<'a> {
    id: WidgetId,
    tree: &'a Rc<RefCell<WidgetTree>>,
}

impl Element<'_> {
    pub(crate) fn new(id: WidgetId, tree: &Rc<RefCell<WidgetTree>>) -> Element<'_> {
        Element { id, tree }
    }

    pub fn id(&self) -> WidgetId {
        self.id
    }

    pub fn alive(&self) -> bool {
        self.tree.borrow().contains(self.id)
    }

    pub fn set_text(&self, text: impl Into<String>) -> bool {
        self.tree.borrow_mut().set_text(self.id, text.into())
    }

    pub fn input_text(&self) -> Option<String> {
        self.tree.borrow().input_text(self.id)
    }

    pub fn set_input(&self, text: impl Into<String>) -> bool {
        self.tree.borrow_mut().set_input_text(self.id, text.into())
    }

    pub fn set_caret_position(&self, byte: usize) -> bool {
        self.tree.borrow_mut().set_caret_position(self.id, byte)
    }

    pub fn set_selection(&self, anchor: usize, caret: usize) -> bool {
        self.tree
            .borrow_mut()
            .set_selection_range(self.id, anchor, caret)
    }

    pub fn set_input_preedit(&self, text: impl Into<String>) -> bool {
        self.tree
            .borrow_mut()
            .set_input_preedit(self.id, text.into())
    }

    pub fn set_checked(&self, checked: bool) -> bool {
        self.tree.borrow_mut().set_checked(self.id, checked)
    }

    pub fn set_selected(&self, selected: bool) -> bool {
        self.tree.borrow_mut().set_selected(self.id, selected)
    }

    pub fn set_disabled(&self, disabled: bool) -> bool {
        self.tree.borrow_mut().set_disabled(self.id, disabled)
    }

    pub fn set_visible(&self, visible: bool) -> bool {
        self.tree.borrow_mut().set_visible(self.id, visible)
    }

    pub fn set_offset(&self, x: i32, y: i32) -> bool {
        self.tree.borrow_mut().set_offset(self.id, x, y)
    }

    pub fn invalidate(&self) -> bool {
        if !self.alive() {
            return false;
        }
        self.tree.borrow_mut().mark_dirty(self.id);
        true
    }

    pub fn set_painter(&self, painter: Rc<dyn CanvasPainter>) -> PainterGuard {
        let token = self.tree.borrow_mut().set_painter(self.id, painter);
        PainterGuard {
            tree: Rc::clone(self.tree),
            id: self.id,
            token,
        }
    }

    pub fn scale(&self) -> f32 {
        self.tree.borrow().scale()
    }

    pub fn rect(&self) -> Option<brul_gui::Rect> {
        self.tree.borrow().rect(self.id)
    }

    pub fn content_origin(&self) -> Option<(i32, i32)> {
        self.tree.borrow().content_origin(self.id)
    }

    pub fn local_point(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        self.tree.borrow().local_point(self.id, x, y)
    }

    pub fn edit_buffer(&self) -> Option<EditBuffer> {
        self.tree.borrow().edit_buffer(self.id)
    }

    pub fn is_input(&self) -> bool {
        self.edit_buffer().is_some()
    }

    pub fn with_edit<R>(&self, edit: impl FnOnce(&mut EditBuffer) -> R) -> Result<R, EditError> {
        self.tree.borrow_mut().with_edit(self.id, edit)
    }

    pub fn caret(&self) -> Option<usize> {
        self.tree.borrow().caret_position(self.id)
    }

    pub fn caret_at_pixel(&self, x: i32, y: i32) -> Option<usize> {
        self.tree.borrow().caret_at_pixel(self.id, x, y)
    }

    pub fn text_layout(&self) -> Option<std::rc::Rc<brul_gui::TextLayout>> {
        self.tree.borrow().text_layout(self.id)
    }

    pub fn selection_rects(&self, anchor: usize, caret: usize) -> Vec<brul_gui::SelectionRect> {
        self.tree.borrow().selection_rects(self.id, anchor, caret)
    }

    pub fn wrap(&self) -> bool {
        self.tree.borrow().wrap(self.id)
    }

    pub fn line_start(&self, byte: usize) -> Option<usize> {
        self.tree.borrow().line_start(self.id, byte)
    }

    pub fn line_end(&self, byte: usize) -> Option<usize> {
        self.tree.borrow().line_end(self.id, byte)
    }

    pub fn caret_above(&self, byte: usize) -> Option<usize> {
        self.tree.borrow().caret_above(self.id, byte)
    }

    pub fn caret_below(&self, byte: usize) -> Option<usize> {
        self.tree.borrow().caret_below(self.id, byte)
    }

    pub fn scrollable(&self) -> bool {
        self.tree.borrow().scrollable(self.id)
    }

    pub fn selection(&self) -> Range<usize> {
        self.tree.borrow().selection_range(self.id).unwrap_or(0..0)
    }

    pub fn hovered(&self) -> bool {
        self.tree.borrow().hovered(self.id)
    }

    pub fn pressed(&self) -> bool {
        self.tree.borrow().pressed(self.id)
    }

    pub fn focused(&self) -> bool {
        self.tree.borrow().focused_id() == Some(self.id)
    }

    pub fn set_hovered(&self, hovered: bool) -> bool {
        self.tree.borrow_mut().set_hovered(self.id, hovered)
    }

    pub fn set_pressed(&self, pressed: bool) -> bool {
        self.tree.borrow_mut().set_pressed(self.id, pressed)
    }

    pub fn set_focused(&self, focused: bool) -> bool {
        let clear = self.tree.borrow().focused_id() == Some(self.id);
        if focused {
            self.tree.borrow_mut().set_focused(Some(self.id))
        } else if clear {
            self.tree.borrow_mut().set_focused(None)
        } else {
            false
        }
    }

    pub fn scroll_by(&self, dy: i32) -> bool {
        self.tree.borrow_mut().scroll_by(self.id, dy)
    }

    pub fn caret_area(&self) -> Option<brul_gui::CaretArea> {
        self.caret().and_then(|byte| self.caret_area_at(byte))
    }

    pub fn caret_area_at(&self, byte: usize) -> Option<brul_gui::CaretArea> {
        self.tree.borrow().caret_area_at(self.id, byte)
    }

    pub fn set_ime_caret_area(&self, area: Option<brul_gui::CaretArea>) -> bool {
        self.tree.borrow_mut().set_ime_caret_area(self.id, area)
    }

    pub fn ime_caret_area(&self) -> Option<brul_gui::CaretArea> {
        self.tree.borrow().ime_caret_area(self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{EventQueue, Services};
    use brul_gui::{CanvasPainter, CanvasSpec, PaintCommand, PaintCtx, Widget};

    struct Probe;

    impl CanvasPainter for Probe {
        fn paint(&self, _ctx: &mut PaintCtx<'_>) -> Vec<PaintCommand> {
            Vec::new()
        }
    }

    #[test]
    fn element_invalidate_marks_widget_dirty() {
        let reactive = brul_reactive::Reactive::new();
        let graph = reactive.handle();
        let widget = Widget::canvas(CanvasSpec::new());
        let id = widget.id();
        let tree = Rc::new(RefCell::new(WidgetTree::new(widget)));
        let context = CapabilityContext::new(
            Services::default(),
            Rc::clone(&tree),
            EventTarget::Widget(id),
            StateId::source("test", "canvas"),
            Rc::new(RefCell::new(Component::new(graph))),
            None,
            EventQueue::default(),
        );
        assert!(tree.borrow_mut().take_dirty().full);

        assert!(context.element().invalidate());
        let dirty = tree.borrow_mut().take_dirty();
        assert!(!dirty.full);
        assert!(dirty.ids.contains(&id));
    }

    #[test]
    fn painter_guard_releases_painter_on_drop() {
        let reactive = brul_reactive::Reactive::new();
        let graph = reactive.handle();
        let widget = Widget::canvas(CanvasSpec::new());
        let id = widget.id();
        let tree = Rc::new(RefCell::new(WidgetTree::new(widget)));
        let context = CapabilityContext::new(
            Services::default(),
            Rc::clone(&tree),
            EventTarget::Widget(id),
            StateId::source("test", "canvas"),
            Rc::new(RefCell::new(Component::new(graph))),
            None,
            EventQueue::default(),
        );
        assert!(tree.borrow_mut().take_dirty().full);
        let guard = context.element().set_painter(Rc::new(Probe));
        assert!(tree.borrow_mut().take_dirty().ids.contains(&id));

        drop(guard);
        assert!(tree.borrow_mut().take_dirty().ids.contains(&id));
    }

    #[test]
    fn dispatch_flags_are_independent() {
        let handled = Dispatch::handled();
        assert!(handled.is_handled());
        assert!(!handled.stops_capabilities());
        assert!(!handled.stops_scripts());

        let capabilities = Dispatch::stop_capabilities();
        assert!(!capabilities.is_handled());
        assert!(capabilities.stops_capabilities());
        assert!(!capabilities.stops_scripts());

        let scripts = Dispatch::stop_scripts();
        assert!(!scripts.is_handled());
        assert!(!scripts.stops_capabilities());
        assert!(scripts.stops_scripts());
    }

    #[test]
    fn dispatch_flags_combine() {
        let combined = Dispatch::handled().and_stop_capabilities();
        assert!(combined.is_handled());
        assert!(combined.stops_capabilities());
        assert!(!combined.stops_scripts());

        let merged = combined | Dispatch::stop_scripts();
        assert_eq!(merged, Dispatch::stop());
    }

    #[test]
    fn bool_into_dispatch_preserves_legacy_stop() {
        assert_eq!(true.into_dispatch(), Dispatch::stop());
        assert_eq!(false.into_dispatch(), Dispatch::CONTINUE);
        assert_eq!(Dispatch::handled().into_dispatch(), Dispatch::handled());
    }
}
