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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DirtyMode {
    #[default]
    Clean,
    All,
    Clock,
    Patch,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirtyIds(Vec<WidgetId>);

impl DirtyIds {
    pub fn contains(&self, id: WidgetId) -> bool {
        self.0.binary_search(&id).is_ok()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn iter(&self) -> std::iter::Copied<std::slice::Iter<'_, WidgetId>> {
        self.0.iter().copied()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn insert(&mut self, id: WidgetId) -> bool {
        match self.0.binary_search(&id) {
            Ok(_) => false,
            Err(at) => {
                self.0.insert(at, id);
                true
            }
        }
    }

    pub fn extend(&mut self, ids: impl IntoIterator<Item = WidgetId>) {
        for id in ids {
            self.insert(id);
        }
    }
}

impl FromIterator<WidgetId> for DirtyIds {
    fn from_iter<T: IntoIterator<Item = WidgetId>>(iter: T) -> Self {
        let mut ids = Self::default();
        ids.extend(iter);
        ids
    }
}

impl<'a> IntoIterator for &'a DirtyIds {
    type Item = WidgetId;
    type IntoIter = std::iter::Copied<std::slice::Iter<'a, WidgetId>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

pub struct DirtyIter<'a> {
    geometry: Option<std::iter::Copied<std::slice::Iter<'a, WidgetId>>>,
    visual: Option<std::iter::Copied<std::slice::Iter<'a, WidgetId>>>,
}

impl Iterator for DirtyIter<'_> {
    type Item = WidgetId;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(ids) = self.geometry.as_mut() {
            if let Some(id) = ids.next() {
                return Some(id);
            }
            self.geometry = None;
        }
        self.visual.as_mut()?.next()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dirty {
    mode: DirtyMode,
    geometry: DirtyIds,
    visual: DirtyIds,
}

impl Dirty {
    pub fn all() -> Self {
        Self {
            mode: DirtyMode::All,
            ..Self::default()
        }
    }

    pub fn clock() -> Self {
        Self {
            mode: DirtyMode::Clock,
            ..Self::default()
        }
    }

    pub fn from_ids(ids: impl IntoIterator<Item = WidgetId>) -> Self {
        let mut dirty = Self::default();
        dirty.extend_visual(ids);
        dirty
    }

    pub fn clear(&mut self) {
        self.geometry.clear();
        self.visual.clear();
        self.mode = DirtyMode::Clean;
    }

    pub fn is_empty(&self) -> bool {
        self.mode == DirtyMode::Clean
    }

    pub fn is_full(&self) -> bool {
        self.mode == DirtyMode::All
    }

    pub fn is_clock(&self) -> bool {
        self.mode == DirtyMode::Clock
    }

    pub fn contains(&self, id: WidgetId) -> bool {
        match self.mode {
            DirtyMode::All => true,
            DirtyMode::Patch => self.geometry.contains(id) || self.visual.contains(id),
            DirtyMode::Clean | DirtyMode::Clock => false,
        }
    }

    pub fn geometry(&self) -> impl Iterator<Item = WidgetId> + '_ {
        self.geometry.iter()
    }

    pub fn visual(&self) -> impl Iterator<Item = WidgetId> + '_ {
        self.visual.iter()
    }

    pub fn extend_geometry(&mut self, ids: impl IntoIterator<Item = WidgetId>) {
        if self.mode == DirtyMode::All {
            return;
        }
        let before = self.geometry.len();
        self.geometry.extend(ids);
        if self.geometry.len() != before {
            self.mode = DirtyMode::Patch;
        }
    }

    pub fn extend_visual(&mut self, ids: impl IntoIterator<Item = WidgetId>) {
        if self.mode == DirtyMode::All {
            return;
        }
        let before = self.visual.len();
        self.visual.extend(ids);
        if self.visual.len() != before {
            self.mode = DirtyMode::Patch;
        }
    }

    pub fn extend(&mut self, other: &Dirty) {
        if other.mode == DirtyMode::All {
            self.set_all();
            return;
        }
        if self.mode == DirtyMode::All {
            return;
        }
        self.extend_geometry(other.geometry());
        self.extend_visual(other.visual());
        if self.mode == DirtyMode::Clean && other.mode == DirtyMode::Clock {
            self.mode = DirtyMode::Clock;
        }
    }

    pub fn set_all(&mut self) {
        self.clear();
        self.mode = DirtyMode::All;
    }

    pub fn set_clock(&mut self) {
        self.clear();
        self.mode = DirtyMode::Clock;
    }
}

impl<'a> IntoIterator for &'a Dirty {
    type Item = WidgetId;
    type IntoIter = DirtyIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        let (geometry, visual) = match self.mode {
            DirtyMode::Patch => (Some(self.geometry.iter()), Some(self.visual.iter())),
            _ => (None, None),
        };
        DirtyIter { geometry, visual }
    }
}

impl std::ops::AddAssign<Dirty> for Dirty {
    fn add_assign(&mut self, other: Dirty) {
        self.extend(&other);
    }
}

impl std::ops::AddAssign<&Dirty> for Dirty {
    fn add_assign(&mut self, other: &Dirty) {
        self.extend(other);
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
