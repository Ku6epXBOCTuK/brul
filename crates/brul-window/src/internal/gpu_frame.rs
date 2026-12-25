use std::collections::HashMap;
use std::rc::Rc;

use brul_gpu::{CLIP_INSTANCE_SIZE, ClipRange, INSTANCE_SIZE, TEXTURE_INSTANCE_SIZE};
use brul_gui::{Dirty, TextEngine, Texture, WidgetId, WidgetSnapshot};

pub(crate) const CLIP: usize = 0;
pub(crate) const SHAPE: usize = 1;
pub(crate) const DECOR: usize = 2;
pub(crate) const GLYPH: usize = 3;
pub(crate) const IMAGE: usize = 4;
const SIZES: [u64; 5] = [
    CLIP_INSTANCE_SIZE,
    INSTANCE_SIZE,
    INSTANCE_SIZE,
    TEXTURE_INSTANCE_SIZE,
    TEXTURE_INSTANCE_SIZE,
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Slot {
    start: usize,
    cap: usize,
}

#[derive(Clone, Copy, Default)]
struct Node {
    slots: [Slot; 5],
}

pub(crate) struct Upload {
    pub buffer: usize,
    pub offset: usize,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct FrameCache {
    buffers: [Vec<u8>; 5],
    nodes: HashMap<WidgetId, Node>,
    textures: HashMap<WidgetId, Rc<Texture>>,
    images: Vec<(u32, u32, Rc<Texture>)>,
    clip_ranges: Vec<ClipRange>,
}

impl FrameCache {
    pub(crate) fn buffer(&self, index: usize) -> &[u8] {
        &self.buffers[index]
    }

    pub(crate) fn images(&self) -> &[(u32, u32, Rc<Texture>)] {
        &self.images
    }

    pub(crate) fn update(
        &mut self,
        snapshot: &WidgetSnapshot,
        engine: &mut TextEngine,
        dirty: &Dirty,
        scale: f32,
    ) -> Vec<Upload> {
        let mut uploads = Vec::new();
        let mut ids: Vec<WidgetId> = if dirty.is_full() {
            snapshot.nodes.iter().map(|node| node.id).collect()
        } else {
            dirty
                .ids()
                .iter()
                .copied()
                .filter(|id| snapshot.index.contains_key(id))
                .collect()
        };
        for slice in &snapshot.borders {
            if let Some(node) = snapshot.nodes.get(slice.after)
                && (dirty.is_full() || dirty.contains(slice.owner) || dirty.contains(node.id))
            {
                ids.push(node.id);
            }
        }
        ids.sort_by_key(|id| snapshot.index.get(id).copied().unwrap_or(usize::MAX));
        ids.dedup();

        let mut commands = Vec::new();
        let requested = Dirty::from_ids(ids.clone());
        brul_gui::draw_commands(snapshot, &requested, engine, scale, &mut commands);

        if dirty.is_full() {
            self.clip_ranges
                .resize(snapshot.nodes.len(), ClipRange::default());
        }
        for &id in &ids {
            let Some(&index) = snapshot.index.get(&id) else {
                continue;
            };
            let current = self.nodes.get(&id).copied().unwrap_or_default();
            let clips = brul_gpu::clip_instances(&snapshot.nodes[index].clips);
            let clip_slot = self.write(
                CLIP,
                current.slots[CLIP],
                &brul_gpu::clip_bytes(&clips),
                &mut uploads,
            );
            self.clip_ranges[index] = ClipRange {
                offset: (clip_slot.start / CLIP_INSTANCE_SIZE as usize) as u32,
                count: clips.len() as u32,
            };
            self.nodes.entry(id).or_default().slots[CLIP] = clip_slot;
        }
        let mut images_dirty = dirty.is_full();
        let mut at = 0;
        while at < commands.len() {
            let index = commands[at].node();
            let end = commands[at..]
                .iter()
                .position(|command| command.node() != index)
                .map_or(commands.len(), |offset| at + offset);
            let group = &commands[at..end];
            at = end;

            let id = snapshot.nodes[index].id;
            let current = self.nodes.get(&id).copied().unwrap_or_default();
            let (parts, image) = {
                let ranges = &self.clip_ranges;
                let shapes = brul_gpu::shape_instances(group, ranges);
                let decor = brul_gpu::decoration_instances(group, ranges);
                let textures = brul_gpu::texture_instances(group, engine.atlas(), ranges);
                let image = textures.images.into_iter().next().map(|batch| {
                    (
                        brul_gpu::texture_instance_bytes(&batch.instances),
                        Rc::clone(&batch.texture),
                    )
                });
                let parts = [
                    (SHAPE, brul_gpu::instance_bytes(&shapes)),
                    (DECOR, brul_gpu::instance_bytes(&decor)),
                    (GLYPH, brul_gpu::texture_instance_bytes(&textures.glyphs)),
                    (
                        IMAGE,
                        image.as_ref().map_or_else(Vec::new, |part| part.0.clone()),
                    ),
                ];
                (parts, image)
            };
            let mut next = current;
            for (buffer, bytes) in parts {
                let slot = self.write(buffer, current.slots[buffer], &bytes, &mut uploads);
                if buffer == IMAGE && slot != current.slots[buffer] {
                    images_dirty = true;
                }
                next.slots[buffer] = slot;
            }
            if let Some((_, texture)) = image {
                self.textures.insert(id, texture);
            } else {
                self.textures.remove(&id);
            }
            self.nodes.insert(id, next);
        }

        if dirty.is_full() {
            let stale: Vec<WidgetId> = self
                .nodes
                .keys()
                .copied()
                .filter(|id| !snapshot.index.contains_key(id))
                .collect();
            if !stale.is_empty() {
                images_dirty = true;
            }
            for id in stale {
                let Some(node) = self.nodes.remove(&id) else {
                    continue;
                };
                self.textures.remove(&id);
                for (buffer, slot) in node.slots.into_iter().enumerate() {
                    self.write(buffer, slot, &[], &mut uploads);
                }
            }
        }

        if images_dirty {
            let images: Vec<_> = self
                .nodes
                .iter()
                .filter_map(|(&id, node)| {
                    let texture = self.textures.get(&id)?;
                    (node.slots[IMAGE].cap > 0).then(|| {
                        (
                            node.slots[IMAGE].start as u32 / TEXTURE_INSTANCE_SIZE as u32,
                            node.slots[IMAGE].cap as u32,
                            Rc::clone(texture),
                        )
                    })
                })
                .collect();
            self.images = images;
        }
        uploads
    }

    fn write(
        &mut self,
        buffer: usize,
        slot: Slot,
        bytes: &[u8],
        uploads: &mut Vec<Upload>,
    ) -> Slot {
        if slot.cap == 0 && bytes.is_empty() {
            return slot;
        }
        let size = SIZES[buffer] as usize;
        let needed = bytes.len().div_ceil(size);
        let target = &mut self.buffers[buffer];
        if needed <= slot.cap {
            let end = slot.start + bytes.len();
            let unchanged = target[slot.start..end].iter().eq(bytes.iter())
                && target[end..slot.start + slot.cap * size]
                    .iter()
                    .all(|&byte| byte == 0);
            if unchanged {
                return slot;
            }
            let mut padded = bytes.to_vec();
            padded.resize(slot.cap * size, 0);
            target[slot.start..slot.start + padded.len()].copy_from_slice(&padded);
            uploads.push(Upload {
                buffer,
                offset: slot.start,
                bytes: padded,
            });
            slot
        } else {
            let cap = needed.max(slot.cap * 2).max(1);
            let start = target.len();
            target.resize(start + cap * size, 0);
            let mut padded = bytes.to_vec();
            padded.resize(cap * size, 0);
            target[start..].copy_from_slice(&padded);
            uploads.push(Upload {
                buffer,
                offset: start,
                bytes: padded,
            });
            if slot.cap > 0 {
                let zeros = vec![0u8; slot.cap * size];
                target[slot.start..slot.start + zeros.len()].copy_from_slice(&zeros);
                uploads.push(Upload {
                    buffer,
                    offset: slot.start,
                    bytes: zeros,
                });
            }
            Slot { start, cap }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brul_gui::{
        ClipRect, Color, Dimension, LayoutStyle, Paint, Shadow, Size, StyleSet, StyleState,
        TextEngine, Widget, WidgetSnapshot, WidgetStyle, WidgetStylePatch, WidgetTree,
    };

    fn snapshot() -> WidgetSnapshot {
        let solid = |color| {
            Widget::column(Vec::new())
                .with_layout(LayoutStyle {
                    width: Dimension::Px(10),
                    height: Dimension::Px(10),
                    ..LayoutStyle::default()
                })
                .with_styles(StyleSet::new(WidgetStyle {
                    background: Paint::Color(color),
                    ..WidgetStyle::default()
                }))
        };
        let mut engine = TextEngine::new();
        let mut tree = WidgetTree::new(Widget::column(vec![
            solid(Color::rgb(255, 0, 0)),
            solid(Color::rgb(0, 255, 0)),
        ]));
        tree.layout(
            &mut engine,
            Size {
                width: 64,
                height: 64,
            },
            1.0,
        )
        .expect("layout");
        tree.snapshot().expect("snapshot").clone()
    }

    #[test]
    fn a_full_update_keeps_absolute_clip_offsets() {
        let mut snapshot = snapshot();
        snapshot.nodes[1].clips = vec![ClipRect::new(1, 2, 3, 4, 0)];
        let mut engine = TextEngine::new();
        let mut cache = FrameCache::default();

        cache.update(&snapshot, &mut engine, &Dirty::all(), 1.0);

        assert_clip_ranges(&cache, &snapshot, &mut engine);
    }

    #[test]
    fn a_partial_update_leaves_other_nodes_bytes_alone() {
        let before = snapshot();
        let mut after = before.clone();
        after.nodes[1].style.background = Paint::Color(Color::rgb(0, 0, 255));
        let mut engine = TextEngine::new();
        let mut cache = FrameCache::default();
        cache.update(&before, &mut engine, &Dirty::all(), 1.0);
        let other = cache.nodes[&before.nodes[0].id].slots[SHAPE];
        let other_bytes = cache.buffer(SHAPE)
            [other.start..other.start + other.cap * INSTANCE_SIZE as usize]
            .to_vec();
        let clips = cache.buffer(CLIP).to_vec();

        cache.update(
            &after,
            &mut engine,
            &Dirty::from_ids(vec![after.nodes[1].id]),
            1.0,
        );

        let other_after = cache.nodes[&before.nodes[0].id].slots[SHAPE];
        assert_eq!(other_after.start, other.start);
        assert_eq!(
            &cache.buffer(SHAPE)[other.start..other.start + other.cap * INSTANCE_SIZE as usize],
            other_bytes.as_slice()
        );
        assert_eq!(cache.buffer(CLIP), clips.as_slice());
    }

    #[test]
    fn a_dirty_parent_updates_the_child_slot() {
        let child = Widget::column(Vec::new())
            .with_layout(LayoutStyle {
                width: Dimension::Px(10),
                height: Dimension::Px(10),
                ..LayoutStyle::default()
            })
            .with_styles(
                StyleSet::new(WidgetStyle {
                    background: Paint::Color(Color::rgb(0, 255, 0)),
                    ..WidgetStyle::default()
                })
                .with(
                    StyleState::Hovered,
                    WidgetStylePatch {
                        background: Some(Paint::Color(Color::rgb(0, 0, 255))),
                        ..WidgetStylePatch::default()
                    },
                ),
            );
        let child_id = child.id();
        let root = Widget::column(vec![child]);
        let root_id = root.id();
        let mut engine = TextEngine::new();
        let mut tree = WidgetTree::new(root);
        tree.layout(
            &mut engine,
            Size {
                width: 64,
                height: 64,
            },
            1.0,
        )
        .expect("layout");
        tree.take_dirty();
        let mut cache = FrameCache::default();
        let before = tree.snapshot().expect("snapshot").clone();
        cache.update(&before, &mut engine, &Dirty::all(), 1.0);
        let slot = cache.nodes[&child_id].slots[SHAPE];
        let old = cache.buffer(SHAPE)[slot.start..slot.start + slot.cap * INSTANCE_SIZE as usize]
            .to_vec();

        tree.set_hovered(child_id, true);
        tree.snapshot().expect("snapshot");
        tree.take_dirty();
        tree.mark_dirty(root_id);
        let dirty = tree.take_dirty();
        assert!(dirty.ids().contains(&child_id));

        let after = tree.snapshot().expect("snapshot").clone();
        cache.update(&after, &mut engine, &dirty, 1.0);
        let slot = cache.nodes[&child_id].slots[SHAPE];
        let new = cache.buffer(SHAPE)[slot.start..slot.start + slot.cap * INSTANCE_SIZE as usize]
            .to_vec();
        assert_ne!(new, old);
    }

    #[test]
    fn a_grown_slot_does_not_move_its_neighbours() {
        let before = snapshot();
        let mut after = before.clone();
        after.nodes[1].style.shadow = Shadow {
            color: Color::rgba(0, 0, 0, 128),
            blur: 1,
            ..Shadow::default()
        };
        let mut engine = TextEngine::new();
        let mut cache = FrameCache::default();
        cache.update(&before, &mut engine, &Dirty::all(), 1.0);
        let neighbour = cache.nodes[&before.nodes[0].id].slots;
        let clip = neighbour[CLIP];

        cache.update(
            &after,
            &mut engine,
            &Dirty::from_ids(vec![after.nodes[1].id]),
            1.0,
        );

        let grown = cache.nodes[&after.nodes[1].id].slots[SHAPE];
        assert_eq!(grown.cap, 2);
        assert!(grown.start > neighbour[SHAPE].start);
        let neighbour_after = cache.nodes[&before.nodes[0].id].slots;
        assert_eq!(neighbour_after[SHAPE].start, neighbour[SHAPE].start);
        assert_eq!(neighbour_after[CLIP].start, clip.start);
    }

    #[test]
    fn an_unchanged_frame_uploads_nothing() {
        let snapshot = snapshot();
        let mut engine = TextEngine::new();
        let mut cache = FrameCache::default();
        cache.update(&snapshot, &mut engine, &Dirty::all(), 1.0);

        let uploads = cache.update(&snapshot, &mut engine, &Dirty::all(), 1.0);

        assert!(uploads.is_empty());
    }

    #[test]
    fn a_partial_update_uploads_only_the_changed_slot() {
        let before = snapshot();
        let mut after = before.clone();
        after.nodes[1].style.background = Paint::Color(Color::rgb(0, 0, 255));
        let mut engine = TextEngine::new();
        let mut cache = FrameCache::default();
        cache.update(&before, &mut engine, &Dirty::all(), 1.0);
        let changed = cache.nodes[&after.nodes[1].id].slots[SHAPE].start;

        let uploads = cache.update(
            &after,
            &mut engine,
            &Dirty::from_ids(vec![after.nodes[1].id]),
            1.0,
        );

        assert!(uploads.iter().any(|upload| upload.buffer == SHAPE
            && upload.offset == changed
            && !upload.bytes.is_empty()));
        assert!(uploads.iter().all(|upload| upload.buffer != CLIP));
    }

    fn assert_clip_ranges(cache: &FrameCache, snapshot: &WidgetSnapshot, engine: &mut TextEngine) {
        let mut ranges = vec![ClipRange::default(); snapshot.nodes.len()];
        for (index, node) in snapshot.nodes.iter().enumerate() {
            let clips = brul_gpu::clip_instances(&node.clips);
            let expected_clips = brul_gpu::clip_bytes(&clips);
            let clip_slot = cache.nodes[&node.id].slots[CLIP];
            assert_eq!(
                &cache.buffer(CLIP)[clip_slot.start..clip_slot.start + expected_clips.len()],
                expected_clips.as_slice()
            );
            ranges[index] = ClipRange {
                offset: (clip_slot.start / CLIP_INSTANCE_SIZE as usize) as u32,
                count: clips.len() as u32,
            };
            let one = Dirty::from_ids(vec![node.id]);
            let mut commands = Vec::new();
            brul_gui::draw_commands(snapshot, &one, engine, 1.0, &mut commands);
            let shapes = brul_gpu::shape_instances(&commands, &ranges);
            let decor = brul_gpu::decoration_instances(&commands, &ranges);
            let textures = brul_gpu::texture_instances(&commands, engine.atlas(), &ranges);
            let parts = [
                (SHAPE, brul_gpu::instance_bytes(&shapes)),
                (DECOR, brul_gpu::instance_bytes(&decor)),
                (GLYPH, brul_gpu::texture_instance_bytes(&textures.glyphs)),
            ];
            for (buffer, expected) in parts {
                let slot = cache.nodes[&node.id].slots[buffer];
                assert_eq!(
                    &cache.buffer(buffer)[slot.start..slot.start + expected.len()],
                    expected.as_slice(),
                    "node {:?} buffer {buffer} clip offset {}",
                    node.id,
                    ranges[index].offset
                );
            }
        }
    }

    fn slots_bytes(cache: &FrameCache, id: WidgetId) -> Vec<Vec<u8>> {
        cache.nodes[&id]
            .slots
            .iter()
            .enumerate()
            .map(|(buffer, slot)| {
                let end = slot.start + slot.cap * SIZES[buffer] as usize;
                cache.buffer(buffer)[slot.start..end].to_vec()
            })
            .collect()
    }

    #[test]
    fn an_incremental_frame_keeps_clip_ranges_in_reused_slots() {
        let mut before = snapshot();
        before.nodes[0].clips = vec![ClipRect::new(0, 0, 10, 10, 0)];
        before.nodes[1].clips = vec![ClipRect::new(1, 2, 3, 4, 0)];
        let mut after = before.clone();
        after.nodes[1].style.background = Paint::Color(Color::rgb(0, 0, 255));
        after.nodes[1].clips = vec![ClipRect::new(2, 3, 4, 5, 0)];
        let mut engine = TextEngine::new();
        let mut cache = FrameCache::default();

        cache.update(&before, &mut engine, &Dirty::all(), 1.0);
        let clip_start = cache.nodes[&after.nodes[1].id].slots[CLIP].start;
        assert!(clip_start > 0);

        cache.update(
            &after,
            &mut engine,
            &Dirty::from_ids(vec![after.nodes[1].id]),
            1.0,
        );

        assert_eq!(
            cache.nodes[&after.nodes[1].id].slots[CLIP].start,
            clip_start
        );
        assert_clip_ranges(&cache, &after, &mut engine);
    }

    #[test]
    fn a_full_update_over_an_existing_cache_keeps_clip_ranges() {
        let mut before = snapshot();
        before.nodes[0].clips = vec![ClipRect::new(0, 0, 10, 10, 0)];
        before.nodes[1].clips = vec![ClipRect::new(1, 2, 3, 4, 0)];
        let mut after = before.clone();
        after.nodes[1].style.background = Paint::Color(Color::rgb(0, 0, 255));
        let mut engine = TextEngine::new();
        let mut cache = FrameCache::default();
        cache.update(&before, &mut engine, &Dirty::all(), 1.0);

        cache.update(&after, &mut engine, &Dirty::all(), 1.0);

        assert_clip_ranges(&cache, &after, &mut engine);
    }

    #[test]
    fn an_incremental_frame_matches_a_fresh_full_frame() {
        let mut before = snapshot();
        before.nodes[0].clips = vec![ClipRect::new(0, 0, 10, 10, 0)];
        before.nodes[1].clips = vec![ClipRect::new(1, 2, 3, 4, 0)];
        let mut after = before.clone();
        after.nodes[1].style.background = Paint::Color(Color::rgb(0, 0, 255));
        after.nodes[1].style.shadow = Shadow {
            color: Color::rgba(0, 0, 0, 128),
            blur: 1,
            ..Shadow::default()
        };
        let mut engine = TextEngine::new();
        let mut incremental = FrameCache::default();
        incremental.update(&before, &mut engine, &Dirty::all(), 1.0);
        incremental.update(
            &after,
            &mut engine,
            &Dirty::from_ids(vec![after.nodes[1].id]),
            1.0,
        );
        let mut full = FrameCache::default();
        full.update(&after, &mut engine, &Dirty::all(), 1.0);

        for node in &after.nodes {
            assert_eq!(
                slots_bytes(&incremental, node.id),
                slots_bytes(&full, node.id)
            );
        }
        assert_clip_ranges(&incremental, &after, &mut engine);
    }

    #[test]
    fn a_transform_frame_uploads_only_shifted_nodes() {
        let list = WidgetId::new(999);
        let rows: Vec<Widget> = (1..=10)
            .map(|id| {
                Widget::column(Vec::new())
                    .with_id(WidgetId::new(id))
                    .with_layout(LayoutStyle {
                        width: Dimension::Px(80),
                        height: Dimension::Px(20),
                        ..LayoutStyle::default()
                    })
                    .with_styles(StyleSet::new(WidgetStyle {
                        background: Paint::Color(Color::rgb(20, 40, 60)),
                        ..WidgetStyle::default()
                    }))
            })
            .collect();
        let root = Widget::column(rows)
            .with_id(list)
            .with_layout(LayoutStyle {
                width: Dimension::Px(80),
                height: Dimension::Px(60),
                ..LayoutStyle::default()
            })
            .with_styles(StyleSet::new(WidgetStyle {
                scroll: true,
                ..WidgetStyle::default()
            }));
        let mut engine = TextEngine::new();
        let mut tree = WidgetTree::new(root);
        let size = Size {
            width: 80,
            height: 60,
        };
        tree.layout(&mut engine, size, 1.0).expect("layout");
        tree.take_dirty();
        let before = tree.snapshot().expect("snapshot").clone();
        let mut incremental = FrameCache::default();
        incremental.update(&before, &mut engine, &Dirty::all(), 1.0);

        assert!(tree.scroll_by(list, 40));
        let after = tree.snapshot().expect("snapshot").clone();
        let dirty = tree.take_dirty();
        let uploads = incremental.update(&after, &mut engine, &dirty, 1.0);

        assert!(matches!(dirty, Dirty::Transform(_)), "dirty {dirty:?}");
        assert!(!uploads.is_empty());
        assert!(uploads.iter().all(|upload| upload.buffer != CLIP));
        assert!(uploads.iter().all(|upload| upload.buffer == SHAPE));
        assert!(uploads.len() <= 10);

        let mut full = FrameCache::default();
        full.update(&after, &mut engine, &Dirty::all(), 1.0);
        for node in &after.nodes {
            assert_eq!(
                slots_bytes(&incremental, node.id),
                slots_bytes(&full, node.id)
            );
        }
    }
}
