use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use brul::frame::{VideoFrame, VideoPlanes, VideoSurface, YuvColor};
use brul::gui::{
    Advance, Dimension, ExternalTexture, Image, LayoutStyle, Revision, Texture, TextureSnapshot,
    Widget,
};
use brul::headless::Headless;
use brul::{
    Backend, Build, Built, ComponentHandle, GpuContext, Runtime, Services, ThemeChannel,
    ThemeIndex, WindowConfig, WindowContent, WindowDef, WindowKey,
};
use brul_window::{NoopPlatformBackendFactory, WindowError};

const SIZE: brul::gui::Size = brul::gui::Size {
    width: 2,
    height: 2,
};

thread_local! {
    static PRODUCER: RefCell<Option<Rc<GpuVideo>>> = const { RefCell::new(None) };
}

struct GpuVideo {
    gpu: GpuContext,
    surface: VideoSurface,
    slot: RefCell<Option<[wgpu::Texture; 3]>>,
    allocations: Cell<u32>,
    revision: Cell<Revision>,
    luma: Cell<u8>,
}

impl GpuVideo {
    fn new(gpu: Option<GpuContext>) -> Self {
        Self {
            gpu: gpu.expect("active renderer gpu context"),
            surface: VideoSurface::new((2, 2)).expect("video surface"),
            slot: RefCell::new(None),
            allocations: Cell::new(0),
            revision: Cell::new(Revision::START),
            luma: Cell::new(235),
        }
    }

    fn plane(&self, width: u32, height: u32) -> wgpu::Texture {
        self.allocations.set(self.allocations.get() + 1);
        self.gpu.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("external-video-plane"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    fn write(&self, texture: &wgpu::Texture, value: u8, bytes_per_row: u32, rows: u32) {
        let data = vec![value; (bytes_per_row * rows) as usize];
        self.gpu.queue().write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(rows),
            },
            wgpu::Extent3d {
                width: texture.width(),
                height: texture.height(),
                depth_or_array_layers: 1,
            },
        );
    }
}

impl ExternalTexture for GpuVideo {
    fn snapshot(&self) -> Rc<TextureSnapshot> {
        Rc::new(TextureSnapshot::video(
            self.revision.get(),
            self.surface.current(),
        ))
    }

    fn advance(&self, _delta: Duration) -> Advance {
        let [y, u, v] = self
            .slot
            .borrow_mut()
            .get_or_insert_with(|| [self.plane(2, 2), self.plane(1, 1), self.plane(1, 1)])
            .clone();
        let luma = self.luma.get();
        self.luma.set(if luma == 235 { 16 } else { 235 });
        self.write(&y, luma, 256, 2);
        self.write(&u, 128, 1, 1);
        self.write(&v, 128, 1, 1);
        let frame = Arc::new(
            VideoFrame::from_gpu(VideoPlanes::I420 { y, u, v }, YuvColor::BT709_LIMITED)
                .expect("gpu video frame"),
        );
        self.surface.publish(frame).expect("publish");
        self.revision.set(self.revision.get().next());
        Advance {
            changed: true,
            animating: false,
        }
    }
}

fn view(
    _theme: ThemeIndex,
    build: &mut Build,
    _component: &ComponentHandle,
) -> Result<Built, brul::ViewError> {
    let producer = Rc::new(GpuVideo::new(build.gpu()));
    PRODUCER.with(|slot| {
        *slot.borrow_mut() = Some(Rc::clone(&producer));
    });
    let texture = Texture::from_external(2, 2, producer).expect("external texture");
    let widget = Widget::image(Image::from(texture)).with_layout(LayoutStyle {
        width: Dimension::Px(2),
        height: Dimension::Px(2),
        ..LayoutStyle::default()
    });
    Ok(Built {
        widget,
        bindings: Vec::new(),
        handlers: Vec::new(),
        props: Vec::new(),
    })
}

fn headless() -> Result<Headless, WindowError> {
    let mut config = WindowConfig::default();
    config.settings.backend = Backend::Gpu;
    Headless::new(config, SIZE)
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
    let index = ((y * SIZE.width + x) * 4) as usize;
    [pixels[index], pixels[index + 1], pixels[index + 2]]
}

#[test]
fn runtime_delivers_active_headless_gpu_context_to_external_video() {
    let mut capture = headless().expect("headless gpu");
    let definition = WindowDef {
        name: "video",
        config: WindowConfig::default(),
        content: WindowContent::Tree {
            view,
            setup: |_| {},
        },
    };
    let mut runtime = Runtime::from_defs(
        vec![definition],
        |_| Ok(()),
        ThemeChannel::new(ThemeIndex::new(0)),
        Arc::new(NoopPlatformBackendFactory),
        Some(capture.gpu().clone()),
    )
    .expect("runtime");
    let (_, tree) = runtime.create_tree(WindowKey(0)).expect("tree");
    capture.layout(&mut tree.borrow_mut()).expect("layout");

    capture
        .render(&mut tree.borrow_mut(), Duration::from_millis(16))
        .expect("first frame");
    assert!(
        tree.borrow_mut()
            .snapshot()
            .expect("scene")
            .has_gpu_only_video()
    );
    let white = capture.pixels().expect("readback");
    for y in 0..2 {
        for x in 0..2 {
            let rgb = pixel(&white, x, y);
            assert!(
                rgb.iter().all(|channel| channel.abs_diff(255) <= 3),
                "expected white, got {rgb:?}"
            );
        }
    }

    capture
        .render(&mut tree.borrow_mut(), Duration::from_millis(16))
        .expect("second frame");
    assert!(
        tree.borrow_mut()
            .snapshot()
            .expect("scene")
            .has_gpu_only_video()
    );
    let black = capture.pixels().expect("readback");
    for y in 0..2 {
        for x in 0..2 {
            let rgb = pixel(&black, x, y);
            assert!(
                rgb.iter().all(|channel| *channel <= 3),
                "expected black, got {rgb:?}"
            );
        }
    }

    let producer = PRODUCER
        .with(|slot| slot.borrow().clone())
        .expect("producer");
    assert_eq!(producer.allocations.get(), 3);
    assert_eq!(producer.revision.get(), Revision::START.next().next());
}

#[test]
fn services_without_gpu_keep_absence_explicit() {
    assert!(Services::default().gpu.is_none());
}
