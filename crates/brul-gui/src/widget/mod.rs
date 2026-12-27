use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::canvas::CanvasSpec;
use crate::effect::EffectSpec;
use crate::image::Image;
use crate::layout::{Direction, LayoutPatch, LayoutStyle, Offset};
use crate::text::TextStyle;

static NEXT_WIDGET_ID: AtomicU32 = AtomicU32::new(1);

const DERIVED_WIDGET_ID_BASE: u32 = 0x8000_0000;

mod event;
mod snapshot;
mod state;
mod style;
#[cfg(test)]
mod tests;
mod text;
mod tree;

pub use crate::edit::{
    ClipboardData, EditBuffer, EditError, ImeApplyOutcome, LineBreakMode, Position, apply_ime,
    normalize_paste,
};
pub use crate::text::TextStylePatch;
pub use brul_event::{
    Event, EventKind, EventSet, ImeKind, KeyCode, KeyModifiers, KeyPress, NamedKey,
    PhysicalKeyCode, RawEvent, RawEventSet, RawKind,
};
pub use brul_ident::{FunctionName, TimerOwner};
pub use event::{
    CaretArea, Dirty, DirtyIter, DispatchEvent, EventTarget, RawUiEvent, UiEvent, WidgetError,
};
pub use snapshot::{BorderSegment, ClipRange, Scene, SceneItem, SnapshotContent};
pub use state::StateId;
pub use style::{Class, Layers, StyleSet, StyleState, Transitions, WidgetStyle, WidgetStylePatch};
pub use text::TextStyleSet;
pub use tree::{ChildSpec, NODE_SIZES, WidgetTree};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct WidgetId(u32);

impl WidgetId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u32 {
        self.0
    }

    pub fn derive(parent: WidgetId, key: u64, path: u64) -> Self {
        let mut hash = 0x9E37_79B9_7F4A_7C15u64;
        for value in [u64::from(parent.get()), key, path] {
            hash = (hash ^ value).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            hash ^= hash >> 31;
        }
        Self(DERIVED_WIDGET_ID_BASE | (hash as u32 & 0x7FFF_FFFF))
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PlatformViewId(StateId);

impl PlatformViewId {
    pub const fn new(state: StateId) -> Self {
        Self(state)
    }

    pub const fn state_id(self) -> StateId {
        self.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlatformViewSpec {
    pub id: PlatformViewId,
    pub source: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Anchor {
    pub target: WidgetId,
}

impl Anchor {
    pub const fn new(target: WidgetId) -> Self {
        Self { target }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WidgetKind {
    View,
    Structure,
    Text,
    Image,
    Canvas,
    PlatformView,
}

macro_rules! define_widget_state {
    ($(($syntax:ident, $gui:ident, $field:ident, $keyword:literal)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub struct WidgetState {
            $(pub $field: bool,)+
            pub visible: bool,
        }

        impl Default for WidgetState {
            fn default() -> Self {
                Self {
                    $($field: false,)+
                    visible: true,
                }
            }
        }
    };
}

brul_style::states!(define_widget_state);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DragRegion {
    #[default]
    Auto,
    Drag,
    NoDrag,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZOrder {
    #[default]
    Flow,
    Backdrop,
    Overlay,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BorderMode {
    #[default]
    Inset,
    GridLines,
}

pub struct Widget {
    id: WidgetId,
    data: Content,
    children: Vec<Widget>,
    layout: LayoutStyle,
    border_mode: BorderMode,
    styles: StyleSet,
    class_table: Option<fn() -> &'static [Class]>,
    class_theme_count: usize,
    class_indices: Vec<usize>,
    state: WidgetState,
    offset: Option<Offset>,
    anchor: Option<Anchor>,
    drag_region: DragRegion,
    focusable: bool,
    z_order: ZOrder,
    modal: bool,
    effect: Option<EffectSpec>,
    #[cfg(debug_assertions)]
    name: Option<&'static str>,
    #[cfg(debug_assertions)]
    source: Option<&'static str>,
}

enum Content {
    View,
    Structure,
    Text {
        content: String,
        styles: Box<TextStyleSet>,
    },
    Image(Image),
    Canvas(CanvasSpec),
    PlatformView(PlatformViewSpec),
}

impl Content {
    fn kind(&self) -> WidgetKind {
        match self {
            Self::View => WidgetKind::View,
            Self::Structure => WidgetKind::Structure,
            Self::Text { .. } => WidgetKind::Text,
            Self::Image(_) => WidgetKind::Image,
            Self::Canvas(_) => WidgetKind::Canvas,
            Self::PlatformView(_) => WidgetKind::PlatformView,
        }
    }

    fn is_group(&self) -> bool {
        matches!(self, Self::View | Self::Structure)
    }

    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::View, Self::View) | (Self::Structure, Self::Structure) => true,
            (
                Self::Text {
                    content: a,
                    styles: x,
                },
                Self::Text {
                    content: b,
                    styles: y,
                },
            ) => a == b && x == y,
            (Self::Image(Image::Raster(a)), Self::Image(Image::Raster(b))) => Rc::ptr_eq(a, b),
            (Self::Image(Image::Vector(a)), Self::Image(Image::Vector(b))) => Rc::ptr_eq(a, b),
            (Self::Canvas(a), Self::Canvas(b)) => a == b,
            (Self::PlatformView(a), Self::PlatformView(b)) => a == b,
            _ => false,
        }
    }
}

impl Widget {
    pub fn view(direction: Direction, children: Vec<Self>) -> Self {
        let mut widget = Self::new(Content::View);
        widget.layout.flex_direction = direction;
        widget.children = children;
        widget
    }

    pub fn structure(children: Vec<Self>) -> Self {
        let mut widget = Self::new(Content::Structure);
        widget.children = children;
        widget
    }

    pub fn set_children(&mut self, children: Vec<Self>) {
        if self.data.is_group() {
            self.children = children;
        }
    }

    pub fn into_children(self) -> Vec<Self> {
        if self.data.is_group() {
            self.children
        } else {
            vec![self]
        }
    }

    pub fn row(children: Vec<Self>) -> Self {
        Self::view(Direction::Row, children)
    }

    pub fn column(children: Vec<Self>) -> Self {
        Self::view(Direction::Column, children)
    }

    pub fn layer(children: Vec<Self>) -> Self {
        Self::column(children).with_z_order(ZOrder::Overlay)
    }

    pub fn with_border_mode(mut self, mode: BorderMode) -> Self {
        self.border_mode = mode;
        self
    }

    pub fn effect(mut self, effect: EffectSpec) -> Self {
        self.effect = Some(effect);
        self
    }

    pub fn with_z_order(mut self, z_order: ZOrder) -> Self {
        self.z_order = z_order;
        self
    }

    pub fn anchored(mut self, anchor: Anchor) -> Self {
        self.anchor = Some(anchor);
        self
    }

    pub fn with_id(mut self, id: WidgetId) -> Self {
        self.id = id;
        self
    }

    pub fn text(content: impl Into<String>) -> Self {
        Self::styled_text(content, TextStyle::default())
    }

    pub fn styled_text(content: impl Into<String>, style: TextStyle) -> Self {
        Self::text_with_styles(content, TextStyleSet::new(style))
    }

    pub fn text_with_styles(content: impl Into<String>, styles: TextStyleSet) -> Self {
        Self::new(Content::Text {
            content: content.into(),
            styles: Box::new(styles),
        })
    }

    pub fn image(image: impl Into<Image>) -> Self {
        Self::new(Content::Image(image.into()))
    }

    pub fn canvas(spec: CanvasSpec) -> Self {
        Self::new(Content::Canvas(spec))
    }

    pub fn platform_view(id: PlatformViewId, source: impl Into<String>) -> Self {
        Self::new(Content::PlatformView(PlatformViewSpec {
            id,
            source: source.into(),
        }))
        .focusable(true)
    }

    fn new(data: Content) -> Self {
        let id = NEXT_WIDGET_ID
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                Some(if current >= DERIVED_WIDGET_ID_BASE - 1 {
                    1
                } else {
                    current + 1
                })
            })
            .unwrap_or(1);
        Self {
            id: WidgetId(id),
            data,
            children: Vec::new(),
            layout: LayoutStyle::default(),
            border_mode: BorderMode::default(),
            styles: StyleSet::default(),
            class_table: None,
            class_theme_count: 1,
            class_indices: Vec::new(),
            state: WidgetState::default(),
            offset: None,
            anchor: None,
            drag_region: DragRegion::Auto,
            focusable: false,
            z_order: ZOrder::default(),
            modal: false,
            effect: None,
            #[cfg(debug_assertions)]
            name: None,
            #[cfg(debug_assertions)]
            source: None,
        }
    }

    #[cfg(debug_assertions)]
    #[inline]
    pub fn debug_named(mut self, name: &'static str) -> Self {
        self.name = Some(name);
        self
    }

    #[cfg(not(debug_assertions))]
    #[inline]
    pub fn debug_named(self, _name: &'static str) -> Self {
        self
    }

    #[cfg(debug_assertions)]
    #[inline]
    pub fn debug_source(mut self, source: &'static str) -> Self {
        self.source = Some(source);
        self
    }

    #[cfg(not(debug_assertions))]
    #[inline]
    pub fn debug_source(self, _source: &'static str) -> Self {
        self
    }

    pub fn id(&self) -> WidgetId {
        self.id
    }

    pub fn kind(&self) -> WidgetKind {
        self.data.kind()
    }

    pub fn with_layout(mut self, layout: LayoutStyle) -> Self {
        self.layout.apply(&LayoutPatch::from(&layout));
        self
    }

    pub fn with_styles(mut self, styles: StyleSet) -> Self {
        self.styles = styles;
        self
    }

    pub fn with_text_styles(mut self, styles: TextStyleSet) -> Self {
        match &mut self.data {
            Content::Text {
                styles: current, ..
            } => **current = styles,
            Content::View
            | Content::Structure
            | Content::Image(_)
            | Content::Canvas(_)
            | Content::PlatformView(_) => {}
        }
        self
    }

    pub fn with_class_table(
        mut self,
        table: fn() -> &'static [Class],
        theme_count: usize,
        indices: &[usize],
    ) -> Self {
        self.class_table = Some(table);
        self.class_theme_count = theme_count.max(1);
        self.class_indices = indices.to_vec();
        self
    }

    pub fn with_class(mut self, class: &Class) -> Self {
        self.layout.apply(&class.layout);
        self.styles.apply_layers(&class.style, class.transitions);
        match &mut self.data {
            Content::Text {
                styles: current, ..
            } => current.apply_layers(&class.text),
            Content::View
            | Content::Structure
            | Content::Image(_)
            | Content::Canvas(_)
            | Content::PlatformView(_) => {}
        }
        self
    }

    pub fn with_offset(mut self, x: i32, y: i32) -> Self {
        self.offset = Some(Offset { x, y });
        self
    }

    pub fn drag_region(mut self, region: DragRegion) -> Self {
        self.drag_region = region;
        self
    }

    pub fn draggable(self, draggable: bool) -> Self {
        self.drag_region(if draggable {
            DragRegion::Drag
        } else {
            DragRegion::Auto
        })
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn modal(mut self, modal: bool) -> Self {
        self.modal = modal;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.state.checked = checked;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.state.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.state.disabled = disabled;
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.state.visible = visible;
        self
    }
}
