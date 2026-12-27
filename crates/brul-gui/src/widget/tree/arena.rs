use super::*;
use crate::rect::ClipRect;
use core::pat::pattern_type;
use std::collections::{HashMap, HashSet};
use std::mem::transmute;
use std::time::Duration;

#[derive(Clone, Copy)]
#[repr(transparent)]
struct NonMaxU32(pattern_type!(u32 is ..=4_294_967_294));

impl NonMaxU32 {
    fn new(value: u32) -> Option<Self> {
        (value != u32::MAX).then(|| unsafe { transmute::<u32, Self>(value) })
    }

    fn get(self) -> u32 {
        unsafe { transmute::<Self, u32>(self) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Slot(u32);

impl Slot {
    pub(super) fn new(index: u32) -> Self {
        Self(index)
    }

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ChildRange {
    start: u32,
    len: u32,
}

impl ChildRange {
    pub(super) fn empty() -> Self {
        Self::default()
    }

    pub(super) fn is_empty(self) -> bool {
        self.len == 0
    }
}

pub(super) struct HotNode {
    pub(super) id: WidgetId,
    pub(super) parent: Option<Slot>,
    pub(super) children: ChildRange,
    pub(super) z_order: ZOrder,
    pub(super) state: WidgetState,
    pub(super) focusable: bool,
}

pub(super) struct ColdNode {
    pub(super) data: Content,
    pub(super) layout: LayoutStyle,
    pub(super) resolved_layout: LayoutStyle,
    pub(super) styles: StyleSet,
    pub(super) class_table: Option<fn() -> &'static [Class]>,
    pub(super) class_theme_count: usize,
    pub(super) class_indices: Vec<usize>,
    pub(super) class_name: Option<String>,
    pub(super) class_resolver: Option<fn(ThemeIndex, &str) -> Option<Class>>,
    pub(super) class: Option<Class>,
    pub(super) offset: Option<Offset>,
    pub(super) anchor: Option<Anchor>,
    pub(super) drag_region: DragRegion,
    pub(super) modal: bool,
    pub(super) effect: Option<EffectSpec>,
    #[cfg(debug_assertions)]
    pub(super) name: Option<&'static str>,
    #[cfg(debug_assertions)]
    pub(super) source: Option<&'static str>,
    pub(super) scroll: Option<ScrollState>,
    pub(super) border_mode: BorderMode,
}

pub(super) struct ScrollState {
    pub(super) offset: i32,
    pub(super) extent: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct VisualSource(u8);

impl VisualSource {
    const NONE: Self = Self(0);
    const CANVAS: Self = Self(1);
    const EFFECT: Self = Self(2);
    const EXTERNAL: Self = Self(4);

    fn from_cold(cold: &ColdNode) -> Self {
        let mut visual = Self::NONE;
        match &cold.data {
            Content::Image(image) if image.is_external() => visual.0 |= Self::EXTERNAL.0,
            Content::Canvas(spec) if spec.animated => visual.0 |= Self::CANVAS.0,
            _ => {}
        }
        if cold.effect.as_ref().is_some_and(|effect| effect.animated) {
            visual.0 |= Self::EFFECT.0;
        }
        visual
    }

    fn contains(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    fn animated(self) -> bool {
        self.contains(Self::CANVAS) || self.contains(Self::EFFECT)
    }
}

pub(super) struct ActiveEntry {
    pub(super) slot: Slot,
    transition: Option<Box<Transition>>,
    visual: VisualSource,
}

impl ActiveEntry {
    pub(super) fn is_external(&self) -> bool {
        self.visual.contains(VisualSource::EXTERNAL)
    }

    pub(super) fn is_canvas(&self) -> bool {
        self.visual.contains(VisualSource::CANVAS)
    }
}

#[derive(Default)]
struct ActiveAnimations {
    index: Vec<Option<NonMaxU32>>,
    entries: Vec<ActiveEntry>,
}

impl ActiveAnimations {
    fn entry(&self, slot: Slot) -> Option<&ActiveEntry> {
        let at = (*self.index.get(slot.index())?)?.get();
        Some(&self.entries[at as usize])
    }

    fn entry_mut(&mut self, slot: Slot) -> Option<&mut ActiveEntry> {
        let at = (*self.index.get(slot.index())?)?.get();
        Some(&mut self.entries[at as usize])
    }

    fn transition(&self, slot: Slot) -> Option<&Transition> {
        self.entry(slot)?.transition.as_deref()
    }

    fn any_animated(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.transition.is_some() || entry.visual.animated())
    }

    fn refresh(&mut self, slot: Slot, visual: VisualSource) {
        match self.entry_mut(slot) {
            Some(entry) => {
                entry.visual = visual;
                if entry.visual == VisualSource::NONE && entry.transition.is_none() {
                    self.remove(slot);
                }
            }
            None if visual != VisualSource::NONE => self.insert(slot, None, visual),
            None => {}
        }
    }

    fn set_transition(&mut self, slot: Slot, transition: Option<Box<Transition>>) {
        if transition.is_none() {
            let Some(entry) = self.entry_mut(slot) else {
                return;
            };
            entry.transition = None;
            if entry.visual == VisualSource::NONE {
                self.remove(slot);
            }
            return;
        }
        match self.entry_mut(slot) {
            Some(entry) => entry.transition = transition,
            None => self.insert(slot, transition, VisualSource::NONE),
        }
    }

    fn insert(&mut self, slot: Slot, transition: Option<Box<Transition>>, visual: VisualSource) {
        let at = u32::try_from(self.entries.len()).expect("active entry index");
        let at = NonMaxU32::new(at).expect("active entry index");
        self.entries.push(ActiveEntry {
            slot,
            transition,
            visual,
        });
        if slot.index() >= self.index.len() {
            self.index.resize(slot.index() + 1, None);
        }
        self.index[slot.index()] = Some(at);
    }

    fn remove(&mut self, slot: Slot) {
        let Some(at) = self.index.get_mut(slot.index()).and_then(Option::take) else {
            return;
        };
        let removed = self.entries.swap_remove(at.get() as usize);
        debug_assert_eq!(removed.slot, slot);
        if let Some(moved) = self.entries.get(at.get() as usize) {
            self.index[moved.slot.index()] = Some(at);
        }
    }

    fn clear(&mut self) {
        self.index.clear();
        self.entries.clear();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FreeRange {
    start: u32,
    len: u32,
}

#[derive(Default)]
struct Links {
    slots: Vec<Slot>,
    free: Vec<FreeRange>,
}

impl Links {
    fn slice(&self, range: ChildRange) -> &[Slot] {
        let start = range.start as usize;
        &self.slots[start..start + range.len as usize]
    }

    fn alloc(&mut self, len: usize) -> ChildRange {
        if len == 0 {
            return ChildRange::empty();
        }
        let len = u32::try_from(len).expect("child count");
        for (at, range) in self.free.iter().enumerate() {
            if range.len >= len {
                let start = range.start;
                if range.len == len {
                    self.free.remove(at);
                } else {
                    self.free[at] = FreeRange {
                        start: start + len,
                        len: range.len - len,
                    };
                }
                return ChildRange { start, len };
            }
        }
        let start = u32::try_from(self.slots.len()).expect("link index");
        self.slots.resize(self.slots.len() + len as usize, Slot(0));
        ChildRange { start, len }
    }

    fn release(&mut self, range: ChildRange) {
        if range.is_empty() {
            return;
        }
        let end = self.slots.len() as u32;
        if range.start + range.len == end {
            self.slots.truncate(range.start as usize);
        }
        let mut start = range.start;
        let mut len = range.len;
        let mut at = 0;
        while at < self.free.len() {
            let range = self.free[at];
            if range.start + range.len == start {
                start = range.start;
                len += range.len;
                self.free.remove(at);
                continue;
            }
            if start + len == range.start {
                len += range.len;
                self.free.remove(at);
                continue;
            }
            if range.start > start {
                break;
            }
            at += 1;
        }
        if start + len != end {
            let position = self.free.partition_point(|range| range.start < start);
            self.free.insert(position, FreeRange { start, len });
        }
    }

    fn write(&mut self, range: ChildRange, children: &[Slot]) {
        let start = range.start as usize;
        self.slots[start..start + children.len()].copy_from_slice(children);
    }
}

pub(super) struct Arena {
    hot: Vec<HotNode>,
    cold: Vec<ColdNode>,
    index: HashMap<WidgetId, Slot>,
    free: Vec<Slot>,
    links: Links,
    active: ActiveAnimations,
}

pub(super) struct SceneChildren<'a> {
    arena: &'a Arena,
    children: &'a [Slot],
    z_order: usize,
    at: usize,
}

impl<'a> Iterator for SceneChildren<'a> {
    type Item = Slot;

    fn next(&mut self) -> Option<Slot> {
        while self.z_order < 3 {
            let wanted = [ZOrder::Backdrop, ZOrder::Flow, ZOrder::Overlay][self.z_order];
            while self.at < self.children.len() {
                let slot = self.children[self.at];
                self.at += 1;
                if self.arena.hot(slot).z_order == wanted {
                    return Some(slot);
                }
            }
            self.z_order += 1;
            self.at = 0;
        }
        None
    }
}

pub(super) struct HitChildren<'a> {
    arena: &'a Arena,
    children: &'a [Slot],
    remaining: &'a [Slot],
    phase: usize,
}

impl<'a> Iterator for HitChildren<'a> {
    type Item = Slot;

    fn next(&mut self) -> Option<Slot> {
        while self.phase < 2 {
            let wanted = [ZOrder::Overlay, ZOrder::Flow][self.phase];
            while let Some((&last, rest)) = self.remaining.split_last() {
                self.remaining = rest;
                if self.arena.hot(last).z_order == wanted {
                    return Some(last);
                }
            }
            self.phase += 1;
            self.remaining = self.children;
        }
        None
    }
}

impl Arena {
    pub(super) fn new() -> Self {
        Self {
            hot: Vec::new(),
            cold: Vec::new(),
            index: HashMap::new(),
            free: Vec::new(),
            links: Links::default(),
            active: ActiveAnimations::default(),
        }
    }

    pub(super) fn clear(&mut self) {
        self.hot.clear();
        self.cold.clear();
        self.index.clear();
        self.free.clear();
        self.links = Links::default();
        self.active.clear();
    }

    pub(super) fn len(&self) -> usize {
        self.hot.len()
    }

    pub(super) fn indices(&self) -> impl Iterator<Item = Slot> + use<> {
        (0..self.hot.len() as u32).map(Slot)
    }

    pub(super) fn live_slots(&self) -> impl Iterator<Item = Slot> + '_ {
        self.index.values().copied()
    }

    pub(super) fn slot(&self, id: WidgetId) -> Option<Slot> {
        self.index.get(&id).copied()
    }

    pub(super) fn contains(&self, id: WidgetId) -> bool {
        self.index.contains_key(&id)
    }

    pub(super) fn live_slot(&self, slot: Slot) -> Option<&HotNode> {
        let hot = &self.hot[slot.index()];
        (self.index.get(&hot.id) == Some(&slot)).then_some(hot)
    }

    pub(super) fn hot(&self, slot: Slot) -> &HotNode {
        &self.hot[slot.index()]
    }

    pub(super) fn cold(&self, slot: Slot) -> &ColdNode {
        &self.cold[slot.index()]
    }

    pub(super) fn update(&mut self, slot: Slot, update: impl FnOnce(&mut HotNode, &mut ColdNode)) {
        let (hot, cold) = (&mut self.hot[slot.index()], &mut self.cold[slot.index()]);
        update(hot, cold);
        let visual = VisualSource::from_cold(cold);
        self.active.refresh(slot, visual);
    }

    pub(super) fn active(&self) -> &[ActiveEntry] {
        &self.active.entries
    }

    pub(super) fn any_animated(&self) -> bool {
        self.active.any_animated()
    }

    pub(super) fn transition(&self, slot: Slot) -> Option<&Transition> {
        self.active.transition(slot)
    }

    pub(super) fn set_transition(&mut self, slot: Slot, transition: Option<Transition>) {
        self.active.set_transition(slot, transition.map(Box::new));
    }

    pub(super) fn advance_transitions(&mut self, delta: Duration, touched: &mut Vec<Slot>) -> bool {
        let start = touched.len();
        let mut active_count = 0;
        let mut running = false;
        for entry in &mut self.active.entries {
            let Some(transition) = entry.transition.as_mut() else {
                continue;
            };
            touched.push(entry.slot);
            active_count += 1;
            if transition.advance(delta) {
                running = true;
            } else {
                touched.push(entry.slot);
            }
        }
        for &slot in &touched[start + active_count..] {
            self.active.set_transition(slot, None);
        }
        running
    }

    pub(super) fn parent(&self, slot: Slot) -> Option<Slot> {
        self.hot[slot.index()].parent
    }

    pub(super) fn style(&self, slot: Slot) -> WidgetStyle {
        match self.active.transition(slot) {
            Some(transition) => transition.style(),
            None => self.styles(slot).resolve(self.hot(slot).state),
        }
    }

    pub(super) fn styles(&self, slot: Slot) -> StyleSet {
        let cold = self.cold(slot);
        let mut styles = cold.styles.clone();
        if let Some(class) = &cold.class {
            styles.apply_layers(&class.style, class.transitions);
        }
        styles
    }

    pub(super) fn layout_style(&self, slot: Slot) -> &LayoutStyle {
        &self.cold(slot).resolved_layout
    }

    pub(super) fn resolve_layout(layout: &LayoutStyle, class: Option<&Class>) -> LayoutStyle {
        let mut resolved = layout.clone();
        if let Some(class) = class {
            resolved.apply(&class.layout);
        }
        resolved
    }

    pub(super) fn layout_children(&self, slot: Slot) -> &[Slot] {
        self.links.slice(self.hot[slot.index()].children)
    }

    pub(super) fn scene_children(&self, slot: Slot) -> SceneChildren<'_> {
        SceneChildren {
            arena: self,
            children: self.layout_children(slot),
            z_order: 0,
            at: 0,
        }
    }

    pub(super) fn hit_children(&self, slot: Slot) -> HitChildren<'_> {
        let children = self.layout_children(slot);
        HitChildren {
            arena: self,
            children,
            remaining: children,
            phase: 0,
        }
    }

    pub(super) fn flow_children(&self, slot: Slot) -> impl Iterator<Item = Slot> + '_ {
        self.layout_children(slot)
            .iter()
            .copied()
            .filter(move |&child| self.hot(child).z_order == ZOrder::Flow)
    }

    pub(super) fn insert(
        &mut self,
        hot: HotNode,
        cold: ColdNode,
        children: &[Slot],
        parent: Option<Slot>,
    ) -> Slot {
        let id = hot.id;
        let range = self.links.alloc(children.len());
        let mut hot = hot;
        hot.children = range;
        hot.parent = parent;
        let slot = match self.free.pop() {
            Some(slot) => {
                self.hot[slot.index()] = hot;
                self.cold[slot.index()] = cold;
                slot
            }
            None => {
                self.hot.push(hot);
                self.cold.push(cold);
                Slot((self.hot.len() - 1) as u32)
            }
        };
        self.links.write(range, children);
        for &child in children {
            self.hot[child.index()].parent = Some(slot);
        }
        self.index.insert(id, slot);
        let visual = VisualSource::from_cold(&self.cold[slot.index()]);
        self.active.refresh(slot, visual);
        slot
    }

    pub(super) fn detach_children_extend(&mut self, slot: Slot, out: &mut Vec<Slot>) {
        let range = self.hot[slot.index()].children;
        out.extend_from_slice(self.links.slice(range));
        self.links.release(range);
        self.hot[slot.index()].children = ChildRange::empty();
    }

    pub(super) fn set_children(&mut self, slot: Slot, children: &[Slot]) {
        let old = self.hot[slot.index()].children;
        let range = if old.len as usize == children.len() {
            old
        } else {
            self.links.release(old);
            self.links.alloc(children.len())
        };
        self.links.write(range, children);
        self.hot[slot.index()].children = range;
        for &child in children {
            self.hot[child.index()].parent = Some(slot);
        }
    }

    pub(super) fn release(&mut self, slot: Slot) {
        let id = self.hot[slot.index()].id;
        debug_assert!(self.hot[slot.index()].children.is_empty());
        self.index.remove(&id);
        self.active.remove(slot);
        self.free.push(slot);
    }
}

#[derive(Default)]
pub(super) struct HitScratch {
    pub(super) clips: Vec<ClipRect>,
    pub(super) path: Vec<Slot>,
    pub(super) active: Vec<WidgetId>,
}

impl HitScratch {
    pub(super) fn clear(&mut self) {
        self.clips.clear();
        self.path.clear();
    }
}

#[derive(Default)]
pub(super) struct LineScratch {
    pub(super) roots: Vec<Slot>,
    pub(super) cells: Vec<Slot>,
    pub(super) grid: super::grid_lines::Scratch,
}

#[derive(Default)]
pub(super) struct Scratch {
    pub(super) hit: HitScratch,
    pub(super) lines: LineScratch,
    pub(super) keys: Vec<u32>,
    pub(super) dirty_stack: Vec<WidgetId>,
    pub(super) dirty_set: HashSet<WidgetId>,
    pub(super) shifted: Vec<Slot>,
    pub(super) geometry_ids: HashSet<WidgetId>,
    pub(super) visual_ids: HashSet<WidgetId>,
    pub(super) slots: HashSet<Slot>,
    pub(super) topmost: Vec<Slot>,
    pub(super) anchor_slots: Vec<(Slot, Anchor)>,
    pub(super) insert_keys: Vec<Slot>,
    pub(super) remove_stack: Vec<Slot>,
    pub(super) reconcile_slots: Vec<Slot>,
    pub(super) reconcile_next: Vec<Slot>,
    pub(super) reconcile_paint: Vec<WidgetId>,
    pub(super) reconcile_removed: Vec<Slot>,
    pub(super) by_id: HashMap<WidgetId, Slot>,
    pub(super) seen_textures: HashSet<*const crate::texture::Texture>,
    pub(super) changed: Vec<WidgetId>,
    pub(super) touched: Vec<Slot>,
    pub(super) buckets: Vec<Vec<crate::widget::SceneItem>>,
    pub(super) dirty: crate::widget::Dirty,
}
