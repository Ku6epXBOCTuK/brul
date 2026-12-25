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
pub enum Dirty {
    #[default]
    Empty,
    Clock,
    Transform(Vec<WidgetId>),
    Paint(Vec<WidgetId>),
    Rebuild,
}

impl Dirty {
    pub fn all() -> Self {
        Self::Rebuild
    }

    pub fn from_ids(ids: impl Into<Vec<WidgetId>>) -> Self {
        let ids = ids.into();
        if ids.is_empty() {
            Self::Empty
        } else {
            Self::Paint(ids)
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    pub fn is_full(&self) -> bool {
        matches!(self, Self::Rebuild)
    }

    pub fn is_transform(&self) -> bool {
        matches!(self, Self::Transform(_))
    }

    pub fn ids(&self) -> &[WidgetId] {
        match self {
            Self::Transform(ids) | Self::Paint(ids) => ids,
            Self::Empty | Self::Clock | Self::Rebuild => &[],
        }
    }

    pub fn contains(&self, id: WidgetId) -> bool {
        self.is_full() || self.ids().contains(&id)
    }
}

impl std::ops::AddAssign<Dirty> for Dirty {
    fn add_assign(&mut self, other: Dirty) {
        *self = match (std::mem::take(self), other) {
            (Self::Rebuild, _) | (_, Self::Rebuild) => Self::Rebuild,
            (Self::Empty, other) => other,
            (current, Self::Empty) => current,
            (Self::Clock, other) => other,
            (current, Self::Clock) => current,
            (Self::Paint(mut ids), Self::Paint(other))
            | (Self::Paint(mut ids), Self::Transform(other))
            | (Self::Transform(mut ids), Self::Paint(other)) => {
                ids.extend(other);
                Self::Paint(ids)
            }
            (Self::Transform(mut ids), Self::Transform(other)) => {
                ids.extend(other);
                Self::Transform(ids)
            }
        };
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum WidgetError {
    #[error("widget tree is not laid out yet")]
    NoLayout,
    #[error("invalid DPI scale")]
    InvalidScale,
    #[error("layout: {0}")]
    Layout(#[from] LayoutError),
    #[error("text: {0}")]
    Text(#[from] TextError),
}
