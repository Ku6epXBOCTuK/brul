use brul_event::{Event, RawEvent};

use super::WidgetId;
use crate::layout::LayoutError;
use crate::text::TextError;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CaretArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum EventTarget {
    Window,
    Widget(WidgetId),
}

impl EventTarget {
    pub fn chain(self) -> impl Iterator<Item = Self> {
        match self {
            Self::Window => vec![Self::Window].into_iter(),
            Self::Widget(id) => vec![Self::Widget(id), Self::Window].into_iter(),
        }
    }

    pub fn widget(self) -> Option<WidgetId> {
        match self {
            Self::Window => None,
            Self::Widget(id) => Some(id),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UiEvent {
    pub target: EventTarget,
    pub event: Event,
}

impl UiEvent {
    pub fn window(event: Event) -> Self {
        Self {
            target: EventTarget::Window,
            event,
        }
    }

    pub fn widget(id: WidgetId, event: Event) -> Self {
        Self {
            target: EventTarget::Widget(id),
            event,
        }
    }

    pub fn at(target: EventTarget, event: Event) -> Self {
        Self { target, event }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DispatchEvent {
    Raw(RawUiEvent),
    Semantic(UiEvent),
}

impl DispatchEvent {
    pub fn target(&self) -> EventTarget {
        match self {
            Self::Raw(event) => event.target,
            Self::Semantic(event) => event.target,
        }
    }

    pub fn raw(id: WidgetId, event: RawEvent) -> Self {
        Self::Raw(RawUiEvent::widget(id, event))
    }

    pub fn semantic(id: WidgetId, event: Event) -> Self {
        Self::Semantic(UiEvent::widget(id, event))
    }
}

impl From<RawUiEvent> for DispatchEvent {
    fn from(event: RawUiEvent) -> Self {
        Self::Raw(event)
    }
}

impl From<UiEvent> for DispatchEvent {
    fn from(event: UiEvent) -> Self {
        Self::Semantic(event)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawUiEvent {
    pub target: EventTarget,
    pub event: RawEvent,
}

impl RawUiEvent {
    pub fn window(event: RawEvent) -> Self {
        Self {
            target: EventTarget::Window,
            event,
        }
    }

    pub fn widget(id: WidgetId, event: RawEvent) -> Self {
        Self {
            target: EventTarget::Widget(id),
            event,
        }
    }

    pub fn at(target: EventTarget, event: RawEvent) -> Self {
        Self { target, event }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dirty {
    pub geometry: Vec<WidgetId>,
    pub visual: Vec<WidgetId>,
    pub clock: bool,
    pub rebuild: bool,
}

impl Dirty {
    pub fn all() -> Self {
        Self {
            rebuild: true,
            ..Self::default()
        }
    }

    pub fn clock() -> Self {
        Self {
            clock: true,
            ..Self::default()
        }
    }

    pub fn from_ids(ids: impl Into<Vec<WidgetId>>) -> Self {
        Self {
            visual: ids.into(),
            ..Self::default()
        }
    }

    pub fn clear(&mut self) {
        self.geometry.clear();
        self.visual.clear();
        self.clock = false;
        self.rebuild = false;
    }

    pub fn is_empty(&self) -> bool {
        !self.rebuild && !self.clock && self.geometry.is_empty() && self.visual.is_empty()
    }

    pub fn is_full(&self) -> bool {
        self.rebuild
    }

    pub fn contains(&self, id: WidgetId) -> bool {
        self.rebuild || self.geometry.contains(&id) || self.visual.contains(&id)
    }
}

impl<'a> IntoIterator for &'a Dirty {
    type Item = WidgetId;
    type IntoIter = std::iter::Chain<
        std::iter::Copied<std::slice::Iter<'a, WidgetId>>,
        std::iter::Copied<std::slice::Iter<'a, WidgetId>>,
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.geometry
            .iter()
            .copied()
            .chain(self.visual.iter().copied())
    }
}

impl std::ops::AddAssign<Dirty> for Dirty {
    fn add_assign(&mut self, other: Dirty) {
        self.geometry.extend(other.geometry);
        self.visual.extend(other.visual);
        self.clock |= other.clock;
        self.rebuild |= other.rebuild;
    }
}

impl std::ops::AddAssign<&Dirty> for Dirty {
    fn add_assign(&mut self, other: &Dirty) {
        self.geometry.extend_from_slice(&other.geometry);
        self.visual.extend_from_slice(&other.visual);
        self.clock |= other.clock;
        self.rebuild |= other.rebuild;
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum WidgetError {
    #[error("widget tree is not laid out yet")]
    NoLayout,
    #[error("invalid DPI scale")]
    InvalidScale,
    #[error("grid lines require a dense display: grid container")]
    InvalidGridLines,
    #[error("layout: {0}")]
    Layout(#[from] LayoutError),
    #[error("text: {0}")]
    Text(#[from] TextError),
}
