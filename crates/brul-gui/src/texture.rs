use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use brul_frame::{PixelFilter, VideoFrame, VideoSurface};
use resvg::usvg;

use crate::Color;

#[derive(Debug, thiserror::Error)]
pub enum TextureError {
    #[error("failed to decode a PNG image")]
    Png(#[from] image::ImageError),
    #[error("image data is not valid UTF-8")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("failed to parse an SVG image")]
    Svg(#[from] usvg::Error),
    #[error("invalid RGBA data")]
    InvalidRgba,
    #[error("cannot update a region of an external texture")]
    ExternalSource,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TextureRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl TextureRegion {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn full(width: u32, height: u32) -> Self {
        Self::new(0, 0, width, height)
    }

    pub const fn bytes_len(self) -> usize {
        (self.width as usize) * (self.height as usize) * 4
    }

    pub fn union(self, other: Self) -> Self {
        let right = self.x.saturating_add(self.width).max(other.x + other.width);
        let bottom = self
            .y
            .saturating_add(self.height)
            .max(other.y + other.height);
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        Self::new(
            left,
            top,
            right.saturating_sub(left),
            bottom.saturating_sub(top),
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Revision(u64);

impl Revision {
    pub const START: Self = Self(0);

    pub fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

#[derive(Clone, Debug)]
pub enum TextureFrame {
    Rgba(Rc<[u8]>),
    Video(Option<Arc<VideoFrame>>),
}

#[derive(Clone, Debug)]
pub struct TextureSnapshot {
    pub revision: Revision,
    pub frame: TextureFrame,
}

impl TextureSnapshot {
    pub fn rgba(revision: Revision, pixels: Vec<u8>) -> Self {
        Self {
            revision,
            frame: TextureFrame::Rgba(Rc::from(pixels)),
        }
    }

    pub fn video(revision: Revision, frame: Option<Arc<VideoFrame>>) -> Self {
        Self {
            revision,
            frame: TextureFrame::Video(frame),
        }
    }

    pub fn color_at(&self, (width, height): (u32, u32), x: u32, y: u32) -> Option<Color> {
        match &self.frame {
            TextureFrame::Rgba(pixels) => {
                if x >= width || y >= height {
                    return None;
                }
                let index = ((y * width + x) * 4) as usize;
                Some(Color::rgba(
                    pixels[index],
                    pixels[index + 1],
                    pixels[index + 2],
                    pixels[index + 3],
                ))
            }
            TextureFrame::Video(Some(frame)) => {
                let (r, g, b) = frame.cpu_rgb(x, y)?;
                Some(Color::rgb(r, g, b))
            }
            TextureFrame::Video(None) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Advance {
    pub changed: bool,
    pub animating: bool,
}

pub trait ExternalTexture {
    fn snapshot(&self) -> Rc<TextureSnapshot>;
    fn advance(&self, delta: Duration) -> Advance;
}

struct RgbaSource {
    pixels: RefCell<Rc<[u8]>>,
    revision: Cell<Revision>,
    dirty: Cell<Option<TextureRegion>>,
}

impl RgbaSource {
    fn new(pixels: Vec<u8>) -> Self {
        Self {
            pixels: RefCell::new(Rc::from(pixels)),
            revision: Cell::new(Revision::START),
            dirty: Cell::new(None),
        }
    }
}

struct VideoSource {
    surface: VideoSurface,
    cached: RefCell<(u64, Rc<TextureSnapshot>)>,
    seen_generation: Cell<u64>,
    revision: Cell<Revision>,
}

impl VideoSource {
    fn new(surface: &VideoSurface) -> Self {
        let generation = surface.generation();
        let snapshot = Rc::new(TextureSnapshot {
            revision: Revision::START,
            frame: TextureFrame::Video(surface.current()),
        });
        Self {
            surface: surface.clone(),
            cached: RefCell::new((generation, snapshot)),
            seen_generation: Cell::new(generation),
            revision: Cell::new(Revision::START),
        }
    }
}

impl ExternalTexture for VideoSource {
    fn snapshot(&self) -> Rc<TextureSnapshot> {
        let generation = self.surface.generation();
        let mut cached = self.cached.borrow_mut();
        if cached.0 != generation {
            let revision = self.revision.get().next();
            self.revision.set(revision);
            *cached = (
                generation,
                Rc::new(TextureSnapshot::video(revision, self.surface.current())),
            );
        }
        Rc::clone(&cached.1)
    }

    fn advance(&self, _delta: Duration) -> Advance {
        let generation = self.surface.generation();
        let changed = generation != self.seen_generation.get();
        self.seen_generation.set(generation);
        Advance {
            changed,
            animating: false,
        }
    }
}

enum Source {
    Rgba(Rc<RgbaSource>),
    External(Rc<dyn ExternalTexture>),
}

pub struct Texture {
    width: u32,
    height: u32,
    source: Source,
    tint: Option<Color>,
    filter: PixelFilter,
}

impl Texture {
    pub fn from_png(bytes: &[u8]) -> Result<Self, TextureError> {
        let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)?.to_rgba8();
        let (width, height) = image.dimensions();

        Ok(Self {
            width,
            height,
            source: Source::Rgba(Rc::new(RgbaSource::new(image.into_raw()))),
            tint: None,
            filter: PixelFilter::default(),
        })
    }

    pub fn empty() -> Self {
        Self {
            width: 1,
            height: 1,
            source: Source::Rgba(Rc::new(RgbaSource::new(vec![0, 0, 0, 0]))),
            tint: None,
            filter: PixelFilter::default(),
        }
    }

    pub fn from_rgba(width: u32, height: u32, pixels: &[u8]) -> Result<Self, TextureError> {
        if width == 0 || height == 0 {
            return Err(TextureError::InvalidRgba);
        }

        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|count| count.checked_mul(4));
        if expected != Some(pixels.len()) {
            return Err(TextureError::InvalidRgba);
        }

        Ok(Self {
            width,
            height,
            source: Source::Rgba(Rc::new(RgbaSource::new(pixels.to_vec()))),
            tint: None,
            filter: PixelFilter::default(),
        })
    }

    pub fn from_external(
        width: u32,
        height: u32,
        source: Rc<dyn ExternalTexture>,
    ) -> Result<Self, TextureError> {
        if width == 0 || height == 0 {
            return Err(TextureError::InvalidRgba);
        }

        Ok(Self {
            width,
            height,
            source: Source::External(source),
            tint: None,
            filter: PixelFilter::default(),
        })
    }

    pub fn from_video(surface: &VideoSurface) -> Self {
        let (width, height) = surface.size();
        Self {
            width,
            height,
            source: Source::External(Rc::new(VideoSource::new(surface))),
            tint: None,
            filter: PixelFilter::Linear,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn filter(&self) -> PixelFilter {
        self.filter
    }

    pub fn with_filter(mut self, filter: PixelFilter) -> Self {
        self.filter = filter;
        self
    }

    pub fn rgba(&self) -> Option<Rc<[u8]>> {
        match &self.source {
            Source::Rgba(source) => Some(Rc::clone(&source.pixels.borrow())),
            Source::External(_) => None,
        }
    }

    pub fn update_region(&self, region: TextureRegion, pixels: &[u8]) -> Result<(), TextureError> {
        let Source::Rgba(source) = &self.source else {
            return Err(TextureError::ExternalSource);
        };
        if region.x.saturating_add(region.width) > self.width
            || region.y.saturating_add(region.height) > self.height
            || region.width == 0
            || region.height == 0
            || pixels.len() != region.bytes_len()
        {
            return Err(TextureError::InvalidRgba);
        }

        let mut buffer = source.pixels.borrow_mut();
        let shared = Rc::make_mut(&mut buffer);
        let stride = self.width as usize * 4;
        let row_bytes = region.width as usize * 4;
        for row in 0..region.height as usize {
            let start = (region.y as usize + row) * stride + region.x as usize * 4;
            shared[start..start + row_bytes]
                .copy_from_slice(&pixels[row * row_bytes..(row + 1) * row_bytes]);
        }
        drop(buffer);

        source.dirty.set(Some(match source.dirty.get() {
            Some(previous) => previous.union(region),
            None => region,
        }));
        source.revision.set(source.revision.get().next());
        Ok(())
    }

    pub fn take_dirty(&self) -> Option<(Revision, TextureRegion, Vec<u8>)> {
        let Source::Rgba(source) = &self.source else {
            return None;
        };
        let region = source.dirty.take()?;
        let pixels = source.pixels.borrow();
        let stride = self.width as usize * 4;
        let row_bytes = region.width as usize * 4;
        let mut packed = vec![0u8; region.bytes_len()];
        for row in 0..region.height as usize {
            let start = (region.y as usize + row) * stride + region.x as usize * 4;
            packed[row * row_bytes..(row + 1) * row_bytes]
                .copy_from_slice(&pixels[start..start + row_bytes]);
        }
        Some((source.revision.get(), region, packed))
    }

    pub fn external_source(&self) -> Option<&Rc<dyn ExternalTexture>> {
        match &self.source {
            Source::Rgba(_) => None,
            Source::External(source) => Some(source),
        }
    }

    pub fn snapshot(&self) -> Rc<TextureSnapshot> {
        match &self.source {
            Source::Rgba(source) => Rc::new(TextureSnapshot {
                revision: source.revision.get(),
                frame: TextureFrame::Rgba(Rc::clone(&source.pixels.borrow())),
            }),
            Source::External(source) => source.snapshot(),
        }
    }

    pub fn advance(&self, delta: Duration) -> Advance {
        match &self.source {
            Source::Rgba(_) => Advance::default(),
            Source::External(source) => source.advance(delta),
        }
    }

    pub fn tint(&self) -> Option<Color> {
        self.tint
    }

    pub fn with_tint(mut self, tint: Color) -> Self {
        self.tint = Some(tint);
        self
    }

    pub fn without_tint(mut self) -> Self {
        self.tint = None;
        self
    }

    pub fn color_at(&self, x: u32, y: u32) -> Option<Color> {
        self.snapshot()
            .color_at((self.width, self.height), x, y)
            .map(|color| match self.tint {
                Some(tint) => color.multiply(tint),
                None => color,
            })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::error::Error as _;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::time::Duration;

    use brul_frame::{CpuPlanes, VideoFrame, VideoSurface, YuvColor};

    use crate::Color;

    use super::{
        Advance, ExternalTexture, Revision, Texture, TextureError, TextureFrame, TextureSnapshot,
    };

    struct Source {
        revision: Cell<Revision>,
        advances: Cell<usize>,
    }

    impl ExternalTexture for Source {
        fn snapshot(&self) -> Rc<TextureSnapshot> {
            let frame = brul_frame::VideoFrame::from_cpu(
                CpuPlanes::I420 {
                    y: Arc::from(vec![16, 16, 16, 16]),
                    u: Arc::from(vec![128]),
                    v: Arc::from(vec![128]),
                    strides: [2, 1, 1],
                },
                (2, 2),
                YuvColor::BT709_LIMITED,
            )
            .expect("video frame");
            Rc::new(TextureSnapshot::video(
                self.revision.get(),
                Some(Arc::new(frame)),
            ))
        }

        fn advance(&self, _delta: Duration) -> Advance {
            self.advances.set(self.advances.get() + 1);
            self.revision.set(self.revision.get().next());
            Advance {
                changed: true,
                animating: false,
            }
        }
    }

    #[test]
    fn texture_error_keeps_the_decoder_source() {
        let Err(error) = Texture::from_png(b"not a png") else {
            panic!("invalid png decoded");
        };

        assert!(matches!(error, TextureError::Png(_)));
        assert!(
            error
                .source()
                .expect("source")
                .downcast_ref::<image::ImageError>()
                .is_some()
        );
        assert_ne!(error.to_string(), TextureError::InvalidRgba.to_string());
    }

    #[test]
    fn an_external_texture_reports_its_revision_and_frame() {
        let source = Rc::new(Source {
            revision: Cell::new(Revision::START),
            advances: Cell::new(0),
        });
        let texture = Texture::from_external(2, 2, Rc::clone(&source) as Rc<dyn ExternalTexture>)
            .expect("external texture");

        assert!(texture.rgba().is_none());
        assert_eq!(texture.snapshot().revision, Revision::START);
        assert!(matches!(
            texture.snapshot().frame,
            TextureFrame::Video(Some(_))
        ));
        let color = texture.color_at(0, 0).expect("pixel");
        assert!(color.r < 10 && color.g < 10 && color.b < 10);

        source.revision.set(Revision::START.next());
        assert_eq!(texture.snapshot().revision, Revision::START.next());
    }

    #[test]
    fn reading_a_snapshot_does_not_advance_the_source() {
        let source = Rc::new(Source {
            revision: Cell::new(Revision::START),
            advances: Cell::new(0),
        });
        let texture = Texture::from_external(2, 2, Rc::clone(&source) as Rc<dyn ExternalTexture>)
            .expect("external texture");

        let first = texture.snapshot();
        for _ in 0..4 {
            let snapshot = texture.snapshot();
            assert_eq!(snapshot.revision, first.revision);
            assert!(matches!(snapshot.frame, TextureFrame::Video(Some(_))));
        }
        assert_eq!(source.advances.get(), 0);

        assert!(texture.advance(Duration::from_millis(1)).changed);
        assert_eq!(source.advances.get(), 1);
        assert_eq!(texture.snapshot().revision, first.revision.next());
    }

    #[test]
    fn video_surface_snapshot_is_cached_per_generation() {
        let surface = VideoSurface::new((2, 2)).expect("surface");
        let texture = Texture::from_video(&surface);
        let empty = texture.snapshot();
        assert!(matches!(empty.frame, TextureFrame::Video(None)));
        assert!(Rc::ptr_eq(&empty, &texture.snapshot()));
        assert!(!texture.advance(Duration::ZERO).changed);

        let frame = Arc::new(
            VideoFrame::from_cpu(
                CpuPlanes::I420 {
                    y: Arc::from(vec![235, 235, 235, 235]),
                    u: Arc::from(vec![128]),
                    v: Arc::from(vec![128]),
                    strides: [2, 1, 1],
                },
                (2, 2),
                YuvColor::BT709_LIMITED,
            )
            .expect("frame"),
        );
        surface.publish(Arc::clone(&frame)).expect("publish");
        assert!(texture.advance(Duration::ZERO).changed);
        let updated = texture.snapshot();
        assert_eq!(updated.revision, empty.revision.next());
        assert!(Rc::ptr_eq(&updated, &texture.snapshot()));
        assert_eq!(updated.color_at((2, 2), 0, 0), Some(Color::WHITE));
        assert!(!texture.advance(Duration::ZERO).changed);
    }
}
