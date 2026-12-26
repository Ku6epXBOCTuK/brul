use super::*;
use crate::rect::ClipRect;
use std::collections::{HashMap, HashSet};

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
    pub(super) transition: Option<Box<Transition>>,
}

pub(super) struct ScrollState {
    pub(super) offset: i32,
    pub(super) extent: Option<u32>,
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
        }
    }

    pub(super) fn clear(&mut self) {
        self.hot.clear();
        self.cold.clear();
        self.index.clear();
        self.free.clear();
        self.links = Links::default();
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

    pub(super) fn cold_mut(&mut self, slot: Slot) -> &mut ColdNode {
        &mut self.cold[slot.index()]
    }

    pub(super) fn get(&self, slot: Slot) -> (&HotNode, &ColdNode) {
        (&self.hot[slot.index()], &self.cold[slot.index()])
    }

    pub(super) fn get_mut(&mut self, slot: Slot) -> (&mut HotNode, &mut ColdNode) {
        (&mut self.hot[slot.index()], &mut self.cold[slot.index()])
    }

    pub(super) fn parent(&self, slot: Slot) -> Option<Slot> {
        self.hot[slot.index()].parent
    }

    pub(super) fn style(&self, slot: Slot) -> WidgetStyle {
        let (hot, cold) = self.get(slot);
        match &cold.transition {
            Some(transition) => transition.style(),
            None => self.styles(slot).resolve(hot.state),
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

    pub(super) fn layout_style(&self, slot: Slot) -> LayoutStyle {
        let cold = self.cold(slot);
        let mut layout = cold.layout.clone();
        if let Some(class) = &cold.class {
            layout.apply(&class.layout);
        }
        layout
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
pub(super) struct Scratch {
    pub(super) hit: HitScratch,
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
    pub(super) buckets: Vec<Vec<crate::widget::SceneItem>>,
}
