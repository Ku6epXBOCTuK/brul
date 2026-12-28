#![feature(pattern_types)]

//! BRUL rendering layer: primitives, text, layout and widgets.
//!
//! ```
//! use brul_gui::{Color, Paint, Rect};
//!
//! let accent = Color::rgb(59, 130, 246);
//! let rect = Rect::new(8, 8, 32, 24)
//!     .with_radius(6)
//!     .with_fill(Paint::Color(accent));
//! assert_eq!(rect.sample(20, 20).fill_coverage, 1.0);
//! assert_eq!(rect.sample(8, 8).fill_coverage, 0.0);
//! assert!(rect.sample(9, 9).fill_coverage > 0.0);
//! ```
//!
//! ```
//! use brul_gui::{Color, Texture};
//!
//! let tinted = Texture::from_rgba(1, 1, &[100, 50, 25, 255])
//!     .expect("texture")
//!     .with_tint(Color::rgb(255, 128, 255));
//! assert_eq!(tinted.color_at(0, 0), Some(Color::rgb(100, 25, 25)));
//! ```
//!
//! ```
//! use brul_gui::{TextEngine, TextStyle};
//!
//! let mut engine = TextEngine::new();
//! let layout = engine
//!     .layout("Hello", &TextStyle::new(16.0), None, 1.0)
//!     .expect("layout");
//! assert_eq!(layout.glyphs.len(), 5);
//! ```
//!
//! ```
//! use brul_gui::{Dimension, LayoutNode, LayoutStyle, Padding, Size, layout};
//!
//! let root = LayoutNode::column(vec![
//!     LayoutNode::leaf(50, 20),
//!     LayoutNode::leaf(50, 20),
//! ])
//! .with_style(LayoutStyle {
//!     width: Dimension::Px(200),
//!     height: Dimension::Px(120),
//!     padding: Padding::all(10),
//!     gap: 5,
//!     ..LayoutStyle::default()
//! });
//! let placed = layout(&root, Size { width: 200, height: 120 }).expect("layout");
//! assert_eq!(placed.children[1].y, 35);
//! ```
//!
//! ```
//! use brul_gui::{Direction, Size, TextEngine, Widget, WidgetTree};
//!
//! let root = Widget::view(Direction::Column, vec![Widget::text("Hello")]);
//! let mut tree = WidgetTree::new(root);
//! let mut engine = TextEngine::new();
//! tree.layout(&mut engine, Size { width: 160, height: 80 }, 1.0)
//!     .expect("layout");
//! let scene = tree.snapshot().expect("scene");
//! assert_eq!(scene.items.len(), 2);
//! ```

#[path = "primitives/animation.rs"]
mod animation;
#[path = "primitives/atlas.rs"]
mod atlas;
#[path = "primitives/border.rs"]
mod border;
#[path = "primitives/canvas.rs"]
mod canvas;
#[path = "primitives/color.rs"]
mod color;
#[path = "primitives/cursor.rs"]
mod cursor;
mod draw;
mod edit;
#[path = "primitives/effect.rs"]
mod effect;
#[path = "primitives/gradient.rs"]
mod gradient;
mod image;
mod paint;
mod rect;
pub mod style;
mod text;
mod texture;
#[path = "primitives/theme.rs"]
mod theme;
mod widget;

use brul_layout as layout;

pub use animation::{Track, Tween, ease_out};
pub use atlas::{Atlas, AtlasFormat, AtlasSlot};
pub use border::{Border, BorderArrays};
pub use brul_frame::{PixelFilter, VideoFrame, VideoSurface};
pub use canvas::{
    CanvasPainter, CanvasSpec, PaintCommand, PaintCtx, PaintGlyph, PaintImage, PaintRect,
    PaintShape,
};
pub use color::Color;
pub use cursor::Cursor;
pub type BorderColors = Sides<Color>;
pub use draw::{DrawCommand, GlyphCommand, ImageCommand, RectCommand, ShapeCommand, draw_commands};
pub use effect::{EFFECT_SLOTS, EffectSpec};
pub use gradient::{Gradient, Paint};
pub use image::{Image, Vector};
pub use layout::{
    Align, AnchorAlign, AnchorSide, Area, AreaTemplate, BorderWidths, Dimension, Direction,
    Display, GridAutoFlow, GridLine, Justify, LayoutBox, LayoutError, LayoutNode, LayoutPatch,
    LayoutStyle, LinePlacement, Offset, Padding, RepeatCount, Sides, Size, TrackSize, layout,
};
pub use paint::Frame;
pub use rect::{ClipRect, Rect, RectSample, Shadow};
pub use text::{
    CaretPosition, CaretStop, InputGeometry, PlacedGlyph, SelectionRect, TextAlign, TextEngine,
    TextError, TextLayout, TextShaper, TextSize, TextStyle, VerticalAlign,
};
pub use texture::{
    Advance, ExternalTexture, Revision, Texture, TextureError, TextureFrame, TextureRegion,
    TextureSnapshot,
};
pub use theme::{ThemeChannel, ThemeIndex, ThemeSwitch};
pub use widget::{
    Anchor, BorderMode, BorderSegment, CaretArea, ChildSpec, Class, ClipRange, ClipboardData,
    Dirty, DirtyIter, DispatchEvent, DragRegion, EditBuffer, EditError, Event, EventKind, EventSet,
    EventTarget, FunctionName, ImeApplyOutcome, ImeKind, KeyCode, KeyModifiers, KeyPress, Layers,
    LineBreakMode, NODE_SIZES, NamedKey, PhysicalKeyCode, PlatformViewId, PlatformViewSpec,
    Position, RawEvent, RawEventSet, RawKind, RawUiEvent, Scene, SceneItem, SnapshotContent,
    StateId, StyleSet, StyleState, TextStylePatch, TextStyleSet, TimerOwner, Transitions, UiEvent,
    Widget, WidgetError, WidgetId, WidgetKind, WidgetState, WidgetStyle, WidgetStylePatch,
    WidgetTree, ZOrder, apply_ime, normalize_paste,
};
