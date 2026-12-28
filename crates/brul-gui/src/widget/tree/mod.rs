use super::style::Transition;
use super::*;
use crate::ThemeIndex;
use crate::canvas::CanvasPainter;
use crate::effect::EffectSpec;
use crate::layout::{Dimension, LayoutBox, Layouter, Offset, Size};
use crate::text::TextLayout;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use self::arena::{Arena, ChildRange, ColdNode, HotNode, Scratch, Slot};
use self::mechanism::StateChange;

mod arena;
mod caret;
mod edit;
mod focus;
mod frame;
mod grid_lines;
mod input;
mod mechanism;
mod pass;
mod pointer;
mod render;

#[cfg(debug_assertions)]
fn debug_ordinal(number: usize) -> String {
    let suffix = match number % 100 {
        11..=13 => "th",
        _ => match number % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        },
    };
    format!("{number}{suffix}")
}

#[doc(hidden)]
pub const NODE_SIZES: (usize, usize) = (size_of::<HotNode>(), size_of::<ColdNode>());

pub enum ChildSpec {
    Keep(WidgetId),
    New(Box<Widget>),
}

pub struct WidgetTree {
    arena: Arena,
    scratch: Scratch,
    root: Slot,
    root_scroll: bool,
    geometry: Option<Geometry>,
    scene: Option<Scene>,
    scene_stale: bool,
    last_patch: Option<Dirty>,
    texts: HashMap<WidgetId, TextVariants>,
    hovered: Vec<WidgetId>,
    pointer: Option<(i32, i32)>,
    hover_dirty: bool,
    pressed: Vec<WidgetId>,
    focused: Option<WidgetId>,
    modal_focus: Option<WidgetId>,
    modifiers: KeyModifiers,
    geometry_dirty: HashSet<WidgetId>,
    visual_dirty: HashSet<WidgetId>,
    reshape: HashSet<Slot>,
    painters: HashMap<WidgetId, Rc<dyn CanvasPainter>>,
    painter_tokens: HashMap<WidgetId, u64>,
    next_painter_token: u64,
    ime_caret_areas: HashMap<WidgetId, CaretArea>,
    stale: HashSet<Slot>,
    rebuild: bool,
    layout_dirty: bool,
    external_animating: bool,
    layouter: Layouter<Slot>,
    theme: ThemeIndex,
    theme_check: Option<fn(ThemeIndex) -> bool>,
}

struct Geometry {
    viewport: Size,
    scale: f32,
    boxes: Vec<LayoutBox>,
}

#[derive(Clone, Debug)]
struct TextVariants {
    base: Rc<TextLayout>,
    hovered: Option<Rc<TextLayout>>,
    pressed: Option<Rc<TextLayout>>,
    checked: Option<Rc<TextLayout>>,
    selected: Option<Rc<TextLayout>>,
    disabled: Option<Rc<TextLayout>>,
    focused: Option<Rc<TextLayout>>,
}

impl TextVariants {
    fn new(base: Rc<TextLayout>) -> Self {
        Self {
            base,
            hovered: None,
            pressed: None,
            checked: None,
            selected: None,
            disabled: None,
            focused: None,
        }
    }

    fn with(mut self, state: StyleState, layout: Rc<TextLayout>) -> Self {
        match state {
            StyleState::Hovered => self.hovered = Some(layout),
            StyleState::Pressed => self.pressed = Some(layout),
            StyleState::Checked => self.checked = Some(layout),
            StyleState::Selected => self.selected = Some(layout),
            StyleState::Disabled => self.disabled = Some(layout),
            StyleState::Focused => self.focused = Some(layout),
        }
        self
    }

    fn resolve(&self, state: WidgetState) -> Rc<TextLayout> {
        let mut layout = &self.base;
        if state.selected {
            layout = self.selected.as_ref().unwrap_or(layout);
        }
        if state.checked {
            layout = self.checked.as_ref().unwrap_or(layout);
        }
        if state.hovered {
            layout = self.hovered.as_ref().unwrap_or(layout);
        }
        if state.focused {
            layout = self.focused.as_ref().unwrap_or(layout);
        }
        if state.pressed {
            layout = self.pressed.as_ref().unwrap_or(layout);
        }
        if state.disabled {
            layout = self.disabled.as_ref().unwrap_or(layout);
        }
        Rc::clone(layout)
    }
}

#[path = "parts/methods.rs"]
mod methods;

fn static_class(
    theme: ThemeIndex,
    table: Option<fn() -> &'static [Class]>,
    theme_count: usize,
    indices: &[usize],
) -> Option<Class> {
    let table = table?;
    let classes = table();
    if theme_count == 0 {
        return None;
    }
    let count = classes.len() / theme_count;
    let mut merged: Option<Class> = None;
    for &index in indices {
        let Some(part) = classes.get(theme.get() * count + index) else {
            continue;
        };
        match &mut merged {
            Some(all) => all.merge(part),
            None => merged = Some(part.clone()),
        }
    }
    merged
}

impl WidgetTree {
    pub fn state(&self, id: WidgetId) -> Option<WidgetState> {
        Some(self.node(id)?.state)
    }

    pub fn set_checked(&mut self, id: WidgetId, checked: bool) -> bool {
        self.set_state(id, StateChange::Animated, |state| state.checked = checked)
    }

    pub fn set_selected(&mut self, id: WidgetId, selected: bool) -> bool {
        self.set_state(id, StateChange::Animated, |state| state.selected = selected)
    }

    pub fn set_disabled(&mut self, id: WidgetId, disabled: bool) -> bool {
        self.set_state(id, StateChange::Animated, |state| state.disabled = disabled)
    }

    pub fn set_theme_check(&mut self, check: fn(ThemeIndex) -> bool) {
        self.theme_check = Some(check);
    }

    pub fn theme(&self) -> ThemeIndex {
        self.theme
    }

    pub fn has_theme(&self, theme: ThemeIndex) -> bool {
        self.theme_check.is_none_or(|check| check(theme))
    }

    pub fn set_theme(&mut self, theme: ThemeIndex) -> bool {
        if self.theme == theme {
            return false;
        }
        self.theme = theme;
        let mut updates = Vec::new();
        for slot in self.arena.indices() {
            let cold = self.arena.cold(slot);
            let dynamic = cold
                .class_name
                .as_deref()
                .zip(cold.class_resolver)
                .and_then(|(name, resolver)| resolver(theme, name));
            updates.push((self.arena.hot(slot).id, dynamic));
        }
        let mut changed = false;
        for (id, class) in updates {
            changed |= self.apply_class_inner(id, class);
        }
        changed
    }

    pub fn apply_class_name(
        &mut self,
        id: WidgetId,
        name: Option<String>,
        resolver: Option<fn(ThemeIndex, &str) -> Option<Class>>,
    ) -> bool {
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        if self.arena.cold(slot).class_name == name {
            self.arena
                .update(slot, |_, cold| cold.class_resolver = resolver);
            return false;
        }
        self.arena.update(slot, |_, cold| {
            cold.class_name = name.clone();
            cold.class_resolver = resolver;
        });
        let class = name
            .as_deref()
            .and_then(|name| resolver.and_then(|resolver| resolver(self.theme, name)));
        self.apply_class_inner(id, class)
    }

    pub fn has_class_name(
        &self,
        name: &str,
        resolver: Option<fn(ThemeIndex, &str) -> Option<Class>>,
    ) -> bool {
        resolver.is_some_and(|resolver| resolver(self.theme, name).is_some())
    }

    pub fn apply_class(&mut self, id: WidgetId, class: Option<&Class>) -> bool {
        self.apply_class_inner(id, class.cloned())
    }

    pub fn set_layout(&mut self, id: WidgetId, patch: LayoutPatch) -> bool {
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        let previous = self.arena.layout_style(slot).clone();
        self.arena.update(slot, |_, cold| {
            cold.layout.apply(&patch);
            cold.resolved_layout = Arena::resolve_layout(&cold.layout, cold.class.as_ref());
        });
        if self.arena.layout_style(slot) == &previous {
            return false;
        }
        self.stale.insert(slot);
        self.texts.remove(&id);
        self.invalidate_layout();
        true
    }

    fn apply_class_inner(&mut self, id: WidgetId, dynamic: Option<Class>) -> bool {
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        let cold = self.arena.cold(slot);
        let mut class = static_class(
            self.theme,
            cold.class_table,
            cold.class_theme_count,
            &cold.class_indices,
        );
        let has_base = class.is_some();
        if has_base {
            if let (Some(all), Some(dynamic)) = (class.as_mut(), dynamic.as_ref()) {
                all.merge(dynamic);
            }
        } else {
            class = dynamic;
        }
        let class = class.filter(|class| !class.is_empty());
        let (layout, old_text, style) = {
            let cold = self.arena.cold(slot);
            if cold.class == class {
                return false;
            }
            (
                self.arena.layout_style(slot).clone(),
                cold.class
                    .as_ref()
                    .map(|class| class.text.clone())
                    .unwrap_or_default(),
                self.arena.style(slot),
            )
        };
        let target = self.update_visual(slot, StateChange::Animated, |_, cold| {
            cold.class = class;
            cold.resolved_layout = Arena::resolve_layout(&cold.layout, cold.class.as_ref());
        });
        let cold = self.arena.cold(slot);
        let relayout = self.arena.layout_style(slot) != &layout
            || cold
                .class
                .as_ref()
                .map(|class| class.text.clone())
                .unwrap_or_default()
                != old_text
            || !style.relayout().same_layout(&target.relayout());
        self.sync_scroll(slot);
        if relayout {
            self.stale.insert(slot);
            self.texts.remove(&id);
            self.invalidate_layout();
            return true;
        }
        if style.clip != target.clip {
            self.invalidate_snapshot();
        } else {
            self.mark_dirty(id);
        }
        true
    }

    pub fn set_visible(&mut self, id: WidgetId, visible: bool) -> bool {
        if !self.set_state(id, StateChange::Animated, |state| state.visible = visible) {
            return false;
        }
        self.sync_modal_focus();
        self.invalidate_snapshot();
        true
    }

    pub fn set_text(&mut self, id: WidgetId, content: String) -> bool {
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        if !matches!(
            &self.arena.cold(slot).data,
            Content::Text { content: current, .. } if current != &content
        ) {
            return false;
        }
        self.arena.update(slot, |_, cold| {
            if let Content::Text {
                content: current, ..
            } = &mut cold.data
            {
                *current = content;
            }
        });
        self.stale.insert(slot);
        if self.fixed_content_box(slot) {
            self.reshape.insert(slot);
            self.mark_visual(id);
        } else {
            self.invalidate_layout();
        }
        true
    }

    pub fn set_image(&mut self, id: WidgetId, image: Image) -> bool {
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        let Content::Image(current) = &self.arena.cold(slot).data else {
            return false;
        };
        if current.ptr_eq(&image) {
            return false;
        }
        self.arena
            .update(slot, |_, cold| cold.data = Content::Image(image));
        self.stale.insert(slot);
        if self.fixed_content_box(slot) {
            self.mark_visual(id);
        } else {
            self.invalidate_layout();
        }
        true
    }

    fn fixed_content_box(&self, slot: Slot) -> bool {
        let layer = self.arena.layout_style(slot);
        self.geometry.is_some()
            && matches!(layer.width, Dimension::Px(_))
            && matches!(layer.height, Dimension::Px(_))
    }

    pub fn set_offset(&mut self, id: WidgetId, x: i32, y: i32) -> bool {
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        let offset = Offset { x, y };
        if self.arena.cold(slot).offset == Some(offset) {
            return false;
        }
        self.arena
            .update(slot, |_, cold| cold.offset = Some(offset));
        if let Some(geometry) = self.geometry.as_mut() {
            render::set_offset_visual(
                &self.arena,
                slot,
                offset,
                &mut geometry.boxes,
                &mut self.scratch.shifted,
            );
            self.mark_geometry();
        } else {
            self.invalidate_snapshot();
        }
        true
    }

    pub fn set_effect(&mut self, id: WidgetId, effect: EffectSpec) -> bool {
        let Some(slot) = self.arena.slot(id) else {
            return false;
        };
        if self.arena.cold(slot).effect.as_ref() == Some(&effect) {
            return false;
        }
        self.arena
            .update(slot, |_, cold| cold.effect = Some(effect));
        self.mark_dirty(id);
        true
    }

    fn invalidate_layout(&mut self) {
        self.invalidate_snapshot();
        self.layout_dirty = true;
    }

    fn invalidate_snapshot(&mut self) {
        self.scene = None;
        self.rebuild = true;
        self.hover_dirty = true;
        self.geometry_dirty.clear();
        self.visual_dirty.clear();
        self.last_patch = None;
        self.scene_stale = true;
    }

    fn mark_geometry(&mut self) {
        self.hover_dirty = true;
        if self.rebuild {
            return;
        }
        for &slot in &self.scratch.shifted {
            self.geometry_dirty.insert(self.arena.hot(slot).id);
        }
        self.scene_stale = true;
    }

    fn mark_visual(&mut self, id: WidgetId) {
        if self.rebuild {
            return;
        }
        self.dirty_subtree(id);
        for &id in &self.scratch.dirty_set {
            self.visual_dirty.insert(id);
        }
        self.scene_stale = true;
    }

    pub fn reshape_text(&mut self, engine: &mut crate::TextEngine) {
        let reshapes = std::mem::take(&mut self.reshape);
        if reshapes.is_empty() {
            return;
        }
        let Some(geometry) = self.geometry.as_ref() else {
            return;
        };
        let scale = geometry.scale;
        let mut boxes = Vec::with_capacity(reshapes.len());
        for slot in reshapes {
            let layer = self.arena.layout_style(slot);
            let width = geometry.boxes[slot.index()]
                .width
                .saturating_sub(crate::layout::inset_x(layer));
            boxes.push((self.arena.hot(slot).id, Some(width)));
        }
        for (id, width) in boxes {
            if let Some(slot) = self.arena.slot(id) {
                let _ =
                    render::measure_text(&self.arena, slot, engine, &mut self.texts, width, scale);
                self.mark_visual(id);
            }
        }
    }

    pub fn toggle_checked(&mut self, id: WidgetId) -> Option<bool> {
        let checked = !self.node(id)?.state.checked;
        self.set_state(id, StateChange::Animated, |state| state.checked = checked);
        Some(checked)
    }
}
