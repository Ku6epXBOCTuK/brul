use std::fmt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use thiserror::Error;

#[derive(Clone, Debug)]
pub struct GpuContext {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl GpuContext {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self { device, queue }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PixelFilter {
    #[default]
    Nearest,
    Linear,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum YuvMatrix {
    #[default]
    Bt709,
    Bt601,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum YuvRange {
    #[default]
    Limited,
    Full,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct YuvColor {
    pub matrix: YuvMatrix,
    pub range: YuvRange,
}

impl YuvColor {
    pub const BT709_LIMITED: Self = Self {
        matrix: YuvMatrix::Bt709,
        range: YuvRange::Limited,
    };
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum VideoFormat {
    #[default]
    I420,
    Nv12,
}

impl VideoFormat {
    pub fn chroma(self, width: u32, height: u32) -> (u32, u32) {
        (width.div_ceil(2), height.div_ceil(2))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlaneKind {
    Y,
    U,
    V,
    Uv,
}

impl fmt::Display for PlaneKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Y => "y",
            Self::U => "u",
            Self::V => "v",
            Self::Uv => "uv",
        })
    }
}

#[derive(Debug, Error)]
pub enum VideoError {
    #[error("frame size is empty")]
    EmptySize,
    #[error("plane {plane} has format {found:?}, expected {expected:?}")]
    WrongFormat {
        plane: PlaneKind,
        expected: wgpu::TextureFormat,
        found: wgpu::TextureFormat,
    },
    #[error("plane {plane} has size {found:?}, expected {expected:?}")]
    WrongSize {
        plane: PlaneKind,
        expected: (u32, u32),
        found: (u32, u32),
    },
    #[error("plane {plane} is not a 2D texture")]
    NotD2 { plane: PlaneKind },
    #[error("plane {plane} has {found} layers, expected 1")]
    MultipleLayers { plane: PlaneKind, found: u32 },
    #[error("plane {plane} is multisampled")]
    Multisampled { plane: PlaneKind },
    #[error("plane {plane} lacks TEXTURE_BINDING usage")]
    MissingBinding { plane: PlaneKind },
    #[error("plane {plane} has {found} bytes, expected at least {expected}")]
    ShortPlane {
        plane: PlaneKind,
        expected: usize,
        found: usize,
    },
    #[error("frame size {found:?} does not match surface size {expected:?}")]
    SurfaceSize {
        expected: (u32, u32),
        found: (u32, u32),
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoParams {
    pub row_r: [f32; 4],
    pub row_g: [f32; 4],
    pub row_b: [f32; 4],
}

impl VideoParams {
    pub fn from_color(color: YuvColor) -> Self {
        let (ky, oy, kc) = match color.range {
            YuvRange::Limited => (255.0 / 219.0, -16.0 / 219.0, 255.0 / 224.0),
            YuvRange::Full => (1.0, 0.0, 1.0),
        };
        let oc = -128.0 / 255.0;
        let (r_cr, g_cb, g_cr, b_cb) = match color.matrix {
            YuvMatrix::Bt601 => (1.402, -0.344136, -0.714136, 1.772),
            YuvMatrix::Bt709 => (1.5748, -0.187324, -0.468124, 1.8556),
        };
        Self {
            row_r: [ky, 0.0, kc * r_cr, oy + kc * r_cr * oc],
            row_g: [ky, kc * g_cb, kc * g_cr, oy + kc * oc * (g_cb + g_cr)],
            row_b: [ky, kc * b_cb, 0.0, oy + kc * b_cb * oc],
        }
    }

    pub fn rgb(self, y: u8, u: u8, v: u8) -> (u8, u8, u8) {
        let sample = [
            f32::from(y) / 255.0,
            f32::from(u) / 255.0,
            f32::from(v) / 255.0,
            1.0,
        ];
        let dot = |row: [f32; 4]| -> u8 {
            let value = row
                .iter()
                .zip(sample)
                .map(|(coefficient, channel)| coefficient * channel)
                .sum::<f32>()
                .clamp(0.0, 1.0);
            (value * 255.0).round() as u8
        };
        (dot(self.row_r), dot(self.row_g), dot(self.row_b))
    }
}

#[derive(Clone, Debug)]
pub struct PlaneViews {
    _textures: [wgpu::Texture; 3],
    pub y: wgpu::TextureView,
    pub u: wgpu::TextureView,
    pub v: wgpu::TextureView,
}

impl PlaneViews {
    fn new(textures: [wgpu::Texture; 3]) -> Self {
        let y = textures[0].create_view(&wgpu::TextureViewDescriptor::default());
        let u = textures[1].create_view(&wgpu::TextureViewDescriptor::default());
        let v = textures[2].create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            _textures: textures,
            y,
            u,
            v,
        }
    }
}

#[derive(Clone, Debug)]
pub enum VideoPlanes {
    I420 {
        y: wgpu::Texture,
        u: wgpu::Texture,
        v: wgpu::Texture,
    },
    Nv12 {
        y: wgpu::Texture,
        uv: wgpu::Texture,
    },
}

#[derive(Clone, Debug)]
pub enum CpuPlanes {
    I420 {
        y: Arc<[u8]>,
        u: Arc<[u8]>,
        v: Arc<[u8]>,
        strides: [usize; 3],
    },
    Nv12 {
        y: Arc<[u8]>,
        uv: Arc<[u8]>,
        strides: [usize; 2],
    },
}

pub struct VideoFrame {
    id: u64,
    width: u32,
    height: u32,
    format: VideoFormat,
    color: YuvColor,
    cpu_planes: Option<CpuPlanes>,
    views: OnceLock<PlaneViews>,
}

impl fmt::Debug for VideoFrame {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("VideoFrame")
            .field("id", &self.id)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("format", &self.format)
            .field("color", &self.color)
            .finish()
    }
}

impl VideoFrame {
    pub fn from_gpu(planes: VideoPlanes, color: YuvColor) -> Result<Self, VideoError> {
        let (format, views) = match &planes {
            VideoPlanes::I420 { y, u, v } => {
                let size = (y.size().width, y.size().height);
                let chroma = VideoFormat::I420.chroma(size.0, size.1);
                check_plane(PlaneKind::Y, y, wgpu::TextureFormat::R8Unorm, size)?;
                check_plane(PlaneKind::U, u, wgpu::TextureFormat::R8Unorm, chroma)?;
                check_plane(PlaneKind::V, v, wgpu::TextureFormat::R8Unorm, chroma)?;
                (
                    VideoFormat::I420,
                    PlaneViews::new([y.clone(), u.clone(), v.clone()]),
                )
            }
            VideoPlanes::Nv12 { y, uv } => {
                let size = (y.size().width, y.size().height);
                let chroma = VideoFormat::Nv12.chroma(size.0, size.1);
                check_plane(PlaneKind::Y, y, wgpu::TextureFormat::R8Unorm, size)?;
                check_plane(PlaneKind::Uv, uv, wgpu::TextureFormat::Rg8Unorm, chroma)?;
                (
                    VideoFormat::Nv12,
                    PlaneViews::new([y.clone(), uv.clone(), uv.clone()]),
                )
            }
        };
        let (width, height) = match &planes {
            VideoPlanes::I420 { y, .. } | VideoPlanes::Nv12 { y, .. } => {
                (y.size().width, y.size().height)
            }
        };
        if width == 0 || height == 0 {
            return Err(VideoError::EmptySize);
        }
        let views_cell = OnceLock::new();
        let _ = views_cell.set(views);
        Ok(Self {
            id: next_id(),
            width,
            height,
            format,
            color,
            cpu_planes: None,
            views: views_cell,
        })
    }

    pub fn from_cpu(
        planes: CpuPlanes,
        (width, height): (u32, u32),
        color: YuvColor,
    ) -> Result<Self, VideoError> {
        if width == 0 || height == 0 {
            return Err(VideoError::EmptySize);
        }
        let chroma = VideoFormat::I420.chroma(width, height);
        match &planes {
            CpuPlanes::I420 { y, u, v, strides } => {
                check_cpu_plane(PlaneKind::Y, y, strides[0], width as usize, height as usize)?;
                check_cpu_plane(
                    PlaneKind::U,
                    u,
                    strides[1],
                    chroma.0 as usize,
                    chroma.1 as usize,
                )?;
                check_cpu_plane(
                    PlaneKind::V,
                    v,
                    strides[2],
                    chroma.0 as usize,
                    chroma.1 as usize,
                )?;
            }
            CpuPlanes::Nv12 { y, uv, strides } => {
                check_cpu_plane(PlaneKind::Y, y, strides[0], width as usize, height as usize)?;
                check_cpu_plane(
                    PlaneKind::Uv,
                    uv,
                    strides[1],
                    chroma.0 as usize * 2,
                    chroma.1 as usize,
                )?;
            }
        }
        let format = match planes {
            CpuPlanes::I420 { .. } => VideoFormat::I420,
            CpuPlanes::Nv12 { .. } => VideoFormat::Nv12,
        };
        Ok(Self {
            id: next_id(),
            width,
            height,
            format,
            color,
            cpu_planes: Some(planes),
            views: OnceLock::new(),
        })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn format(&self) -> VideoFormat {
        self.format
    }

    pub fn color(&self) -> YuvColor {
        self.color
    }

    pub fn params(&self) -> VideoParams {
        VideoParams::from_color(self.color)
    }

    pub fn cpu_planes(&self) -> Option<&CpuPlanes> {
        self.cpu_planes.as_ref()
    }

    pub fn views(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> &PlaneViews {
        self.views.get_or_init(|| {
            let planes = self
                .cpu_planes
                .as_ref()
                .expect("gpu views are set in from_gpu");
            upload_cpu_planes(device, queue, planes, self.width, self.height, self.format)
        })
    }

    pub fn cpu_rgb(&self, x: u32, y: u32) -> Option<(u8, u8, u8)> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let (luma, blue, red) = match self.cpu_planes()? {
            CpuPlanes::I420 {
                y: plane,
                u,
                v,
                strides,
            } => (
                plane[y as usize * strides[0] + x as usize],
                u[(y / 2) as usize * strides[1] + (x / 2) as usize],
                v[(y / 2) as usize * strides[2] + (x / 2) as usize],
            ),
            CpuPlanes::Nv12 {
                y: plane,
                uv,
                strides,
            } => {
                let at = (y / 2) as usize * strides[1] + (x / 2) as usize * 2;
                (
                    plane[y as usize * strides[0] + x as usize],
                    uv[at],
                    uv[at + 1],
                )
            }
        };
        Some(self.params().rgb(luma, blue, red))
    }
}

#[derive(Clone)]
pub struct VideoSurface {
    state: Arc<Mutex<SurfaceState>>,
}

struct SurfaceState {
    size: (u32, u32),
    frame: Option<Arc<VideoFrame>>,
    generation: u64,
}

impl fmt::Debug for VideoSurface {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        formatter
            .debug_struct("VideoSurface")
            .field("size", &state.size)
            .field("generation", &state.generation)
            .finish()
    }
}

impl VideoSurface {
    pub fn new(size: (u32, u32)) -> Result<Self, VideoError> {
        if size.0 == 0 || size.1 == 0 {
            return Err(VideoError::EmptySize);
        }
        Ok(Self {
            state: Arc::new(Mutex::new(SurfaceState {
                size,
                frame: None,
                generation: 0,
            })),
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .size
    }

    pub fn publish(&self, frame: Arc<VideoFrame>) -> Result<u64, VideoError> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if frame.size() != state.size {
            return Err(VideoError::SurfaceSize {
                expected: state.size,
                found: frame.size(),
            });
        }
        state.frame = Some(frame);
        state.generation += 1;
        Ok(state.generation)
    }

    pub fn clear(&self) -> u64 {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.frame = None;
        state.generation += 1;
        state.generation
    }

    pub fn current(&self) -> Option<Arc<VideoFrame>> {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .frame
            .clone()
    }

    pub fn generation(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .generation
    }
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn check_plane(
    plane: PlaneKind,
    texture: &wgpu::Texture,
    expected: wgpu::TextureFormat,
    size: (u32, u32),
) -> Result<(), VideoError> {
    if texture.dimension() != wgpu::TextureDimension::D2 {
        return Err(VideoError::NotD2 { plane });
    }
    let actual = texture.size();
    if actual.depth_or_array_layers != 1 {
        return Err(VideoError::MultipleLayers {
            plane,
            found: actual.depth_or_array_layers,
        });
    }
    if texture.sample_count() != 1 {
        return Err(VideoError::Multisampled { plane });
    }
    if texture.format() != expected {
        return Err(VideoError::WrongFormat {
            plane,
            expected,
            found: texture.format(),
        });
    }
    if (actual.width, actual.height) != size {
        return Err(VideoError::WrongSize {
            plane,
            expected: size,
            found: (actual.width, actual.height),
        });
    }
    if !texture
        .usage()
        .contains(wgpu::TextureUsages::TEXTURE_BINDING)
    {
        return Err(VideoError::MissingBinding { plane });
    }
    Ok(())
}

fn check_cpu_plane(
    plane: PlaneKind,
    pixels: &[u8],
    stride: usize,
    width: usize,
    height: usize,
) -> Result<(), VideoError> {
    let needed = stride
        .checked_mul(height.saturating_sub(1))
        .and_then(|value| value.checked_add(width))
        .unwrap_or(usize::MAX);
    if pixels.len() < needed {
        return Err(VideoError::ShortPlane {
            plane,
            expected: needed,
            found: pixels.len(),
        });
    }
    Ok(())
}

fn upload_cpu_planes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    planes: &CpuPlanes,
    width: u32,
    height: u32,
    format: VideoFormat,
) -> PlaneViews {
    let chroma = format.chroma(width, height);
    let luma = PlaneUpload {
        device,
        queue,
        width,
        height,
        format: wgpu::TextureFormat::R8Unorm,
        bytes_per_texel: 1,
    };
    let chroma_luma = PlaneUpload {
        width: chroma.0,
        height: chroma.1,
        ..luma
    };
    let chroma_uv = PlaneUpload {
        format: wgpu::TextureFormat::Rg8Unorm,
        bytes_per_texel: 2,
        ..chroma_luma
    };
    match planes {
        CpuPlanes::I420 { y, u, v, strides } => {
            let y_texture = upload_plane(&luma, y, strides[0]);
            let u_texture = upload_plane(&chroma_luma, u, strides[1]);
            let v_texture = upload_plane(&chroma_luma, v, strides[2]);
            PlaneViews::new([y_texture, u_texture, v_texture])
        }
        CpuPlanes::Nv12 { y, uv, strides } => {
            let y_texture = upload_plane(&luma, y, strides[0]);
            let uv_texture = upload_plane(&chroma_uv, uv, strides[1]);
            PlaneViews::new([y_texture.clone(), uv_texture.clone(), uv_texture])
        }
    }
}

#[derive(Clone, Copy)]
struct PlaneUpload<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    bytes_per_texel: usize,
}

fn upload_plane(upload: &PlaneUpload<'_>, pixels: &[u8], stride: usize) -> wgpu::Texture {
    let PlaneUpload {
        device,
        queue,
        width,
        height,
        format,
        bytes_per_texel,
    } = *upload;
    let row_bytes = width as usize * bytes_per_texel;
    let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
    let padded = row_bytes.div_ceil(alignment) * alignment;
    let mut staging = vec![0u8; padded * height as usize];
    for row in 0..height as usize {
        staging[row * padded..row * padded + row_bytes]
            .copy_from_slice(&pixels[row * stride..row * stride + row_bytes]);
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("brul-video-plane"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &staging,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(padded as u32),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    texture
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use super::*;

    fn device() -> (wgpu::Device, wgpu::Queue) {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .expect("adapter");
        let (device, queue) =
            block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
        (device, queue)
    }

    fn block_on<F: Future>(future: F) -> F::Output {
        let mut future = pin!(future);
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(value) => return value,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    fn plane(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test-plane"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
    }

    #[test]
    fn valid_gpu_i420_planes_are_accepted() {
        let (device, queue) = device();
        let y = plane(&device, 4, 2, wgpu::TextureFormat::R8Unorm);
        let u = plane(&device, 2, 1, wgpu::TextureFormat::R8Unorm);
        let v = plane(&device, 2, 1, wgpu::TextureFormat::R8Unorm);
        let frame = VideoFrame::from_gpu(
            VideoPlanes::I420 {
                y: y.clone(),
                u: u.clone(),
                v: v.clone(),
            },
            YuvColor::BT709_LIMITED,
        )
        .expect("frame");
        assert_eq!(frame.format(), VideoFormat::I420);
        assert_eq!(frame.size(), (4, 2));
        assert!(frame.cpu_planes().is_none());
        assert_eq!(frame.views(&device, &queue).y.texture().width(), 4);
    }

    #[test]
    fn wrong_plane_format_and_size_are_rejected() {
        let (device, _) = device();
        let y = plane(&device, 4, 2, wgpu::TextureFormat::R8Unorm);
        let bad_u = plane(&device, 2, 1, wgpu::TextureFormat::R8Uint);
        let error = VideoFrame::from_gpu(
            VideoPlanes::I420 {
                y: y.clone(),
                u: bad_u,
                v: plane(&device, 2, 1, wgpu::TextureFormat::R8Unorm),
            },
            YuvColor::BT709_LIMITED,
        )
        .expect_err("format error");
        assert!(matches!(
            error,
            VideoError::WrongFormat {
                plane: PlaneKind::U,
                ..
            }
        ));
        let error = VideoFrame::from_gpu(
            VideoPlanes::I420 {
                y,
                u: plane(&device, 1, 1, wgpu::TextureFormat::R8Unorm),
                v: plane(&device, 2, 1, wgpu::TextureFormat::R8Unorm),
            },
            YuvColor::BT709_LIMITED,
        )
        .expect_err("size error");
        assert!(matches!(
            error,
            VideoError::WrongSize {
                plane: PlaneKind::U,
                ..
            }
        ));
    }

    #[test]
    fn nv12_uses_rg8_uv_at_chroma_size() {
        let (device, queue) = device();
        let y = plane(&device, 4, 2, wgpu::TextureFormat::R8Unorm);
        let uv = plane(&device, 2, 1, wgpu::TextureFormat::Rg8Unorm);
        let frame = VideoFrame::from_gpu(
            VideoPlanes::Nv12 {
                y: y.clone(),
                uv: uv.clone(),
            },
            YuvColor::default(),
        )
        .expect("frame");
        assert_eq!(frame.format(), VideoFormat::Nv12);
        let views = frame.views(&device, &queue);
        assert_eq!(views.u.texture().format(), wgpu::TextureFormat::Rg8Unorm);
        assert_eq!(views.v.texture().format(), wgpu::TextureFormat::Rg8Unorm);
        assert_eq!(views.u.texture().size(), views.v.texture().size());
    }

    #[test]
    fn surface_publish_is_latest_wins_and_checks_size() {
        let (device, _) = device();
        let surface = VideoSurface::new((4, 2)).expect("surface");
        assert_eq!(surface.generation(), 0);
        assert!(surface.current().is_none());
        let frame = Arc::new(
            VideoFrame::from_gpu(
                VideoPlanes::I420 {
                    y: plane(&device, 4, 2, wgpu::TextureFormat::R8Unorm),
                    u: plane(&device, 2, 1, wgpu::TextureFormat::R8Unorm),
                    v: plane(&device, 2, 1, wgpu::TextureFormat::R8Unorm),
                },
                YuvColor::BT709_LIMITED,
            )
            .expect("frame"),
        );
        assert_eq!(surface.publish(Arc::clone(&frame)).expect("publish"), 1);
        assert_eq!(surface.current().expect("frame").id(), frame.id());
        assert_eq!(surface.clear(), 2);
        assert!(surface.current().is_none());
        let other = Arc::new(
            VideoFrame::from_gpu(
                VideoPlanes::I420 {
                    y: plane(&device, 8, 2, wgpu::TextureFormat::R8Unorm),
                    u: plane(&device, 4, 1, wgpu::TextureFormat::R8Unorm),
                    v: plane(&device, 4, 1, wgpu::TextureFormat::R8Unorm),
                },
                YuvColor::BT709_LIMITED,
            )
            .expect("frame"),
        );
        assert!(matches!(
            surface.publish(other),
            Err(VideoError::SurfaceSize { .. })
        ));
    }

    #[test]
    fn color_matrices_and_ranges_produce_distinct_rgb() {
        let bt709 = VideoParams::from_color(YuvColor {
            matrix: YuvMatrix::Bt709,
            range: YuvRange::Limited,
        });
        let bt601 = VideoParams::from_color(YuvColor {
            matrix: YuvMatrix::Bt601,
            range: YuvRange::Limited,
        });
        let full = VideoParams::from_color(YuvColor {
            matrix: YuvMatrix::Bt709,
            range: YuvRange::Full,
        });
        assert_eq!(bt709.rgb(16, 128, 128), (0, 0, 0));
        assert_eq!(bt709.rgb(235, 128, 128), (255, 255, 255));
        assert_ne!(bt709.rgb(81, 90, 240), bt601.rgb(81, 90, 240));
        assert_ne!(bt709.rgb(81, 90, 240), full.rgb(81, 90, 240));
    }

    #[test]
    fn cpu_video_frame_uploads_planes_to_gpu() {
        let (device, queue) = device();
        let frame = VideoFrame::from_cpu(
            CpuPlanes::I420 {
                y: Arc::from(vec![81, 82, 83, 84]),
                u: Arc::from(vec![128]),
                v: Arc::from(vec![128]),
                strides: [2, 1, 1],
            },
            (2, 2),
            YuvColor::BT709_LIMITED,
        )
        .expect("frame");
        let views = frame.views(&device, &queue);
        assert_eq!(views.y.texture().size().width, 2);
        assert_eq!(views.u.texture().size().width, 1);
        assert_eq!(
            frame.cpu_rgb(0, 0),
            Some(VideoParams::from_color(YuvColor::BT709_LIMITED).rgb(81, 128, 128))
        );
    }
}
