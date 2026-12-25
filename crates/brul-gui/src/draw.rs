use std::rc::Rc;

use crate::{
    AtlasFormat, AtlasSlot, CanvasPainter, Color, Dirty, Gradient, Image, Paint, PaintCommand,
    PaintCtx, Rect, Shadow, SnapshotContent, TextLayout, TextShaper, Texture, WidgetId,
    WidgetSnapshot, WidgetSnapshotNode, WidgetStyle,
};

#[derive(Clone, Debug)]
pub struct ShapeCommand {
    pub node: usize,
    pub rect: Rect,
    pub shadow: Option<Shadow>,
    pub draw_fill: bool,
    pub opacity: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct GlyphCommand {
    pub node: usize,
    pub x: i32,
    pub y: i32,
    pub slot: AtlasSlot,
    pub tint: Option<Color>,
    pub opacity: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct RectCommand {
    pub node: usize,
    pub rect: [i32; 4],
    pub color: Color,
    pub opacity: f32,
}

#[derive(Clone)]
pub struct ImageCommand {
    pub node: usize,
    pub texture: Rc<Texture>,
    pub tint: Option<Color>,
    pub rect: [i32; 4],
    pub opacity: f32,
}

#[derive(Clone)]
pub enum DrawCommand {
    Shape(ShapeCommand),
    Glyph(GlyphCommand),
    Rect(RectCommand),
    Image(ImageCommand),
}

impl DrawCommand {
    pub fn node(&self) -> usize {
        match self {
            Self::Shape(command) => command.node,
            Self::Glyph(command) => command.node,
            Self::Rect(command) => command.node,
            Self::Image(command) => command.node,
        }
    }
}

pub fn draw_commands(
    snapshot: &WidgetSnapshot,
    dirty: &Dirty,
    shaper: &mut dyn TextShaper,
    scale: f32,
    out: &mut Vec<DrawCommand>,
) {
    out.clear();
    let mut positions = Vec::with_capacity(snapshot.nodes.len());
    for (index, node) in snapshot.nodes.iter().enumerate() {
        if node_is_dirty(dirty, node.id)
            && node.width > 0
            && node.height > 0
            && let Some(opacity) = opacity(node.style.opacity)
        {
            if !matches!(node.content, SnapshotContent::PlatformView { .. }) {
                push_shape(index, node, opacity, out);
            }
            match &node.content {
                SnapshotContent::Text { layout } => {
                    if let Some(layout) = layout {
                        push_glyphs(index, node, layout, 0, opacity, out);
                    }
                }
                SnapshotContent::Image { image } => push_image(index, node, image, opacity, out),
                SnapshotContent::Canvas { painter } => {
                    if let Some(painter) = painter {
                        push_canvas(index, node, painter.as_ref(), opacity, shaper, scale, out);
                    }
                }
                SnapshotContent::View | SnapshotContent::PlatformView { .. } => {}
            }
        }
        positions.push(out.len());
    }

    let mut slices: Vec<_> = snapshot
        .borders
        .iter()
        .filter(|slice| node_is_dirty(dirty, slice.owner))
        .collect();
    slices.sort_by_key(|slice| (slice.after, slice.node));
    for slice in slices.into_iter().rev() {
        let Some(owner) = snapshot.nodes.get(slice.node) else {
            continue;
        };
        let Some(opacity) = opacity(owner.style.opacity) else {
            continue;
        };
        let at = positions.get(slice.after).copied().unwrap_or(out.len());
        let commands = slice.segments.iter().map(|segment| {
            DrawCommand::Shape(ShapeCommand {
                node: slice.after,
                rect: segment.rect.with_fill(Paint::Color(segment.color)),
                shadow: None,
                draw_fill: segment.color.a > 0,
                opacity,
            })
        });
        out.splice(at..at, commands);
    }
}

fn push_shape(index: usize, node: &WidgetSnapshotNode, opacity: f32, out: &mut Vec<DrawCommand>) {
    let shadow = (node.style.shadow.color.a > 0).then_some(node.style.shadow);
    let draw_fill = match node.style.background {
        Paint::Color(color) => color.a > 0,
        Paint::Gradient(Gradient::Linear { angle, from, .. }) => angle != 0.0 && from.a > 0,
    };
    let draw_border = node.border.visible();
    if shadow.is_none() && !draw_fill && !draw_border {
        return;
    }
    let rect = Rect::new(node.x, node.y, node.width, node.height)
        .with_radius(node.style.border_radius)
        .with_fill(node.style.background)
        .with_border(node.border);
    out.push(DrawCommand::Shape(ShapeCommand {
        node: index,
        rect,
        shadow,
        draw_fill,
        opacity,
    }));
}

fn push_glyphs(
    index: usize,
    node: &WidgetSnapshotNode,
    text: &TextLayout,
    shift: i32,
    opacity: f32,
    out: &mut Vec<DrawCommand>,
) {
    let offset = vertical_offset(node, text.size.height);
    for glyph in &text.glyphs {
        let slot = glyph.slot;
        if slot.width == 0 || slot.height == 0 {
            continue;
        }
        out.push(DrawCommand::Glyph(GlyphCommand {
            node: index,
            x: node.content_x.saturating_add(shift).saturating_add(glyph.x),
            y: node
                .content_y
                .saturating_add(glyph.y)
                .saturating_add(offset),
            slot,
            tint: glyph_tint(slot.format, node.style.text),
            opacity,
        }));
    }
}

fn push_canvas(
    index: usize,
    node: &WidgetSnapshotNode,
    painter: &dyn CanvasPainter,
    opacity: f32,
    shaper: &mut dyn TextShaper,
    scale: f32,
    out: &mut Vec<DrawCommand>,
) {
    let mut ctx = PaintCtx::new(
        Rect::new(
            node.content_x,
            node.content_y,
            node.content_width,
            node.content_height,
        ),
        &node.style,
        scale,
        shaper,
    );
    for command in painter.paint(&mut ctx) {
        match command {
            PaintCommand::Shape(shape) => out.push(DrawCommand::Shape(ShapeCommand {
                node: index,
                rect: shape.rect,
                shadow: shape.shadow,
                draw_fill: shape.draw_fill,
                opacity,
            })),
            PaintCommand::Glyph(glyph) => out.push(DrawCommand::Glyph(GlyphCommand {
                node: index,
                x: glyph.x,
                y: glyph.y,
                slot: glyph.slot,
                tint: glyph.tint,
                opacity,
            })),
            PaintCommand::Rect(rect) => out.push(DrawCommand::Rect(RectCommand {
                node: index,
                rect: rect.rect,
                color: rect.color,
                opacity,
            })),
            PaintCommand::Image(image) => out.push(DrawCommand::Image(ImageCommand {
                node: index,
                texture: image.texture,
                tint: image.tint,
                rect: image.rect,
                opacity,
            })),
        }
    }
}

fn push_image(
    index: usize,
    node: &WidgetSnapshotNode,
    image: &Image,
    opacity: f32,
    out: &mut Vec<DrawCommand>,
) {
    let Some((texture, tint)) =
        resolved_image(image, node.content_width, node.content_height, &node.style)
    else {
        return;
    };
    out.push(DrawCommand::Image(ImageCommand {
        node: index,
        texture,
        tint,
        rect: [
            node.content_x,
            node.content_y,
            node.content_width as i32,
            node.content_height as i32,
        ],
        opacity,
    }));
}

fn resolved_image(
    image: &Image,
    width: u32,
    height: u32,
    style: &WidgetStyle,
) -> Option<(Rc<Texture>, Option<Color>)> {
    if width == 0 || height == 0 {
        return None;
    }
    match image {
        Image::Raster(texture) => {
            let tint = match (texture.tint(), style.tint) {
                (Some(texture), Some(style)) => Some(texture.multiply(style)),
                (Some(texture), None) => Some(texture),
                (None, Some(style)) => Some(style),
                (None, None) => None,
            };
            Some((Rc::clone(texture), tint))
        }
        Image::Vector(vector) => {
            let current = style.tint.unwrap_or(style.text);
            vector
                .raster(width, height, current)
                .map(|texture| (texture, None))
        }
    }
}

fn vertical_offset(node: &WidgetSnapshotNode, height: u32) -> i32 {
    node.style
        .vertical_align
        .offset(node.content_height, height) as i32
}

fn glyph_tint(format: AtlasFormat, color: Color) -> Option<Color> {
    match format {
        AtlasFormat::Mask => Some(color),
        AtlasFormat::Color => None,
    }
}

fn node_is_dirty(dirty: &Dirty, id: WidgetId) -> bool {
    dirty.full || dirty.ids.contains(&id)
}

fn opacity(value: f32) -> Option<f32> {
    let value = if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        1.0
    };
    (value > 0.0).then_some(value)
}

#[cfg(test)]
#[cfg(test)]
#[path = "draw/tests.rs"]
mod tests;
