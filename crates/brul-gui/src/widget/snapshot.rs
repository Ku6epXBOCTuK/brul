use super::*;
use crate::Color;
use crate::canvas::CanvasPainter;
use crate::effect::EffectSpec;
use crate::image::Image;
use crate::layout::Size;
use crate::rect::ClipRect;
use crate::rect::Rect;
use crate::text::TextLayout;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone)]
pub struct WidgetSnapshot {
    pub size: Size,
    pub nodes: Vec<WidgetSnapshotNode>,
    pub index: HashMap<WidgetId, usize>,
    pub borders: Vec<ResolvedBorders>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderSegment {
    pub rect: Rect,
    pub color: Color,
}

#[derive(Clone, Debug)]
pub struct ResolvedBorders {
    pub owner: WidgetId,
    pub node: usize,
    pub after: usize,
    pub segments: Vec<BorderSegment>,
}

impl WidgetSnapshot {
    pub fn node(&self, id: WidgetId) -> Option<&WidgetSnapshotNode> {
        self.index.get(&id).map(|&at| &self.nodes[at])
    }
}

#[derive(Clone)]
pub enum SnapshotContent {
    View,
    Text {
        layout: Option<Rc<TextLayout>>,
    },
    Image {
        image: Image,
    },
    Canvas {
        painter: Option<Rc<dyn CanvasPainter>>,
    },
    PlatformView {
        spec: PlatformViewSpec,
    },
}

impl SnapshotContent {
    pub fn kind(&self) -> WidgetKind {
        match self {
            Self::View => WidgetKind::View,
            Self::Text { .. } => WidgetKind::Text,
            Self::Image { .. } => WidgetKind::Image,
            Self::Canvas { .. } => WidgetKind::Canvas,
            Self::PlatformView { .. } => WidgetKind::PlatformView,
        }
    }
}

#[derive(Clone)]
pub struct WidgetSnapshotNode {
    pub id: WidgetId,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub border: crate::Border,
    pub content_x: i32,
    pub content_y: i32,
    pub content_width: u32,
    pub content_height: u32,
    pub state: WidgetState,
    pub style: WidgetStyle,
    pub content: SnapshotContent,
    pub effect: Option<EffectSpec>,
    pub clips: Vec<ClipRect>,
}

impl WidgetSnapshotNode {
    pub(crate) fn same_child_clip(&self, fresh: &Self) -> bool {
        self.x == fresh.x
            && self.y == fresh.y
            && self.width == fresh.width
            && self.height == fresh.height
            && self.style.relayout() == fresh.style.relayout()
    }
}
