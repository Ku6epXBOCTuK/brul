use std::sync::Arc;

use brul::frame::{
    VideoFormat, VideoFrame, VideoPlanes, VideoSurface, YuvColor, YuvMatrix, YuvRange,
};
use brul::wgpu;

pub const FRAME_WIDTH: u32 = 640;
pub const FRAME_HEIGHT: u32 = 360;
pub const CHROMA_WIDTH: u32 = FRAME_WIDTH / 2;
pub const CHROMA_HEIGHT: u32 = FRAME_HEIGHT / 2;
pub const FPS: u32 = 60;
pub const TOTAL_FRAMES: u32 = 300;
const ROW_ALIGN: u32 = 256;
const BAR_WIDTH: u32 = FRAME_WIDTH / 8;

pub const BAR_COLORS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [255, 255, 0],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 0, 0],
    [0, 0, 255],
    [0, 0, 0],
];

pub fn format_timecode(frame: u32) -> String {
    let shown = frame % TOTAL_FRAMES;
    let total = TOTAL_FRAMES;
    let seconds = shown / FPS;
    let hundredths = (shown % FPS) * 100 / FPS;
    let total_seconds = total / FPS;
    format!(
        "{:02}:{:02}.{:02} / {:02}:{:02}.00  FRAME {:03}",
        seconds / 60,
        seconds % 60,
        hundredths,
        total_seconds / 60,
        total_seconds % 60,
        shown
    )
}

pub struct YuvPixels {
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}

fn rgb_to_yuv(rgb: [u8; 3], color: YuvColor) -> (u8, u8, u8) {
    let (kr, kb) = match color.matrix {
        YuvMatrix::Bt601 => (0.299, 0.114),
        YuvMatrix::Bt709 => (0.2126, 0.0722),
    };
    let kg = 1.0 - kr - kb;
    let r = f64::from(rgb[0]) / 255.0;
    let g = f64::from(rgb[1]) / 255.0;
    let b = f64::from(rgb[2]) / 255.0;
    let y = kr * r + kg * g + kb * b;
    let cb = (b - y) / (2.0 * (1.0 - kb));
    let cr = (r - y) / (2.0 * (1.0 - kr));
    let (yset, yscale, cscale) = match color.range {
        YuvRange::Limited => (16.0, 219.0, 224.0),
        YuvRange::Full => (0.0, 255.0, 255.0),
    };
    let to_byte = |value: f64| value.round().clamp(0.0, 255.0) as u8;
    (
        to_byte(yset + yscale * y),
        to_byte(128.0 + cscale * cb),
        to_byte(128.0 + cscale * cr),
    )
}

fn luma(color: YuvColor, white: bool) -> u8 {
    match (color.range, white) {
        (YuvRange::Limited, true) => 235,
        (YuvRange::Limited, false) => 16,
        (YuvRange::Full, true) => 255,
        (YuvRange::Full, false) => 0,
    }
}

pub fn frame_bits(frame: u32) -> [bool; 8] {
    std::array::from_fn(|bit| (frame >> bit) & 1 == 1)
}

pub fn generate(frame: u32, color: YuvColor) -> YuvPixels {
    let mut y = vec![0u8; (FRAME_WIDTH * FRAME_HEIGHT) as usize];
    let mut u = vec![128u8; (CHROMA_WIDTH * CHROMA_HEIGHT) as usize];
    let mut v = vec![128u8; (CHROMA_WIDTH * CHROMA_HEIGHT) as usize];

    for (bar, rgb) in BAR_COLORS.iter().enumerate() {
        let (yb, ub, vb) = rgb_to_yuv(*rgb, color);
        let x0 = bar as u32 * BAR_WIDTH;
        for row in 0..FRAME_HEIGHT {
            let start = (row * FRAME_WIDTH + x0) as usize;
            y[start..start + BAR_WIDTH as usize].fill(yb);
        }
        let cx0 = bar as u32 * (BAR_WIDTH / 2);
        for row in 0..CHROMA_HEIGHT {
            let start = (row * CHROMA_WIDTH + cx0) as usize;
            u[start..start + (BAR_WIDTH / 2) as usize].fill(ub);
            v[start..start + (BAR_WIDTH / 2) as usize].fill(vb);
        }
    }

    let bits = frame_bits(frame);
    let white = luma(color, true);
    let black = luma(color, false);
    for row in 0..32 {
        for x in 0..256u32 {
            let bit = (x / 32) as usize;
            y[(row * FRAME_WIDTH + x) as usize] = if bits[bit] { white } else { black };
        }
    }
    for row in 0..16 {
        let start = (row * CHROMA_WIDTH) as usize;
        u[start..start + 128].fill(128);
        v[start..start + 128].fill(128);
    }

    let marker_x = frame.wrapping_mul(8) % FRAME_WIDTH;
    for row in 288..304 {
        for dx in 0..64u32 {
            let x = (marker_x + dx) % FRAME_WIDTH;
            y[(row * FRAME_WIDTH + x) as usize] = white;
        }
    }
    let chroma_x0 = marker_x / 2;
    for row in 144..152 {
        for dx in 0..32u32 {
            let x = (chroma_x0 + dx) % CHROMA_WIDTH;
            u[(row * CHROMA_WIDTH + x) as usize] = 128;
            v[(row * CHROMA_WIDTH + x) as usize] = 128;
        }
    }

    YuvPixels { y, u, v }
}

fn aligned_stride(row_bytes: u32) -> u32 {
    row_bytes.div_ceil(ROW_ALIGN) * ROW_ALIGN
}

fn upload_r8(queue: &wgpu::Queue, texture: &wgpu::Texture, width: u32, height: u32, data: &[u8]) {
    let row_bytes = width as usize;
    let stride = aligned_stride(width) as usize;
    let mut padded = vec![0u8; stride * height as usize];
    for row in 0..height as usize {
        let source = row * row_bytes;
        let target = row * stride;
        padded[target..target + row_bytes].copy_from_slice(&data[source..source + row_bytes]);
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &padded,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(stride as u32),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

fn upload_uv(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    u: &[u8],
    v: &[u8],
) {
    let row_bytes = width as usize * 2;
    let stride = aligned_stride(row_bytes as u32) as usize;
    let mut padded = vec![0u8; stride * height as usize];
    for row in 0..height as usize {
        let target = row * stride;
        for x in 0..width as usize {
            let source = row * width as usize + x;
            padded[target + x * 2] = u[source];
            padded[target + x * 2 + 1] = v[source];
        }
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &padded,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(stride as u32),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}

fn texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("video probe source plane"),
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
    })
}

enum SlotTextures {
    Nv12 {
        y: wgpu::Texture,
        uv: wgpu::Texture,
    },
    I420 {
        y: wgpu::Texture,
        u: wgpu::Texture,
        v: wgpu::Texture,
    },
}

impl SlotTextures {
    fn new(device: &wgpu::Device, format: VideoFormat) -> Self {
        let diff = wgpu::TextureFormat::R8Unorm;
        match format {
            VideoFormat::Nv12 => Self::Nv12 {
                y: texture(device, FRAME_WIDTH, FRAME_HEIGHT, diff),
                uv: texture(
                    device,
                    CHROMA_WIDTH,
                    CHROMA_HEIGHT,
                    wgpu::TextureFormat::Rg8Unorm,
                ),
            },
            VideoFormat::I420 => Self::I420 {
                y: texture(device, FRAME_WIDTH, FRAME_HEIGHT, diff),
                u: texture(device, CHROMA_WIDTH, CHROMA_HEIGHT, diff),
                v: texture(device, CHROMA_WIDTH, CHROMA_HEIGHT, diff),
            },
        }
    }

    fn upload(&self, queue: &wgpu::Queue, pixels: &YuvPixels) {
        match self {
            Self::Nv12 { y, uv } => {
                upload_r8(queue, y, FRAME_WIDTH, FRAME_HEIGHT, &pixels.y);
                upload_uv(queue, uv, CHROMA_WIDTH, CHROMA_HEIGHT, &pixels.u, &pixels.v);
            }
            Self::I420 { y, u, v } => {
                upload_r8(queue, y, FRAME_WIDTH, FRAME_HEIGHT, &pixels.y);
                upload_r8(queue, u, CHROMA_WIDTH, CHROMA_HEIGHT, &pixels.u);
                upload_r8(queue, v, CHROMA_WIDTH, CHROMA_HEIGHT, &pixels.v);
            }
        }
    }

    fn planes(&self) -> VideoPlanes {
        match self {
            Self::Nv12 { y, uv } => VideoPlanes::Nv12 {
                y: y.clone(),
                uv: uv.clone(),
            },
            Self::I420 { y, u, v } => VideoPlanes::I420 {
                y: y.clone(),
                u: u.clone(),
                v: v.clone(),
            },
        }
    }
}

struct Slot {
    textures: SlotTextures,
    last: Option<Arc<VideoFrame>>,
}

pub struct VideoSource {
    format: VideoFormat,
    color: YuvColor,
    surface: VideoSurface,
    slots: Vec<Slot>,
}

impl VideoSource {
    pub fn new(format: VideoFormat, color: YuvColor, surface: VideoSurface) -> Self {
        Self {
            format,
            color,
            surface,
            slots: Vec::new(),
        }
    }

    pub fn produce(&mut self, gpu: &brul::GpuContext, frame_number: u32) -> Arc<VideoFrame> {
        let pixels = generate(frame_number, self.color);
        let current = self.surface.current().map(|frame| frame.id());
        let reusable = self.slots.iter().position(|slot| match &slot.last {
            None => true,
            Some(frame) => Some(frame.id()) != current && Arc::strong_count(frame) == 1,
        });
        let index = match reusable {
            Some(index) => {
                self.slots[index].last = None;
                index
            }
            None => {
                self.slots.push(Slot {
                    textures: SlotTextures::new(gpu.device(), self.format),
                    last: None,
                });
                self.slots.len() - 1
            }
        };
        let slot = &mut self.slots[index];
        slot.textures.upload(gpu.queue(), &pixels);
        let frame = Arc::new(
            VideoFrame::from_gpu(slot.textures.planes(), self.color).expect("probe frame is valid"),
        );
        slot.last = Some(Arc::clone(&frame));
        self.surface
            .publish(Arc::clone(&frame))
            .expect("frame size matches surface");
        frame
    }
}

#[cfg(test)]
mod tests {
    use brul::frame::{YuvColor, YuvMatrix, YuvRange};

    use super::{
        BAR_COLORS, CHROMA_HEIGHT, CHROMA_WIDTH, FRAME_HEIGHT, FRAME_WIDTH, format_timecode,
        frame_bits, generate, rgb_to_yuv,
    };

    const COLOR: YuvColor = YuvColor {
        matrix: YuvMatrix::Bt709,
        range: YuvRange::Limited,
    };

    #[test]
    fn pattern_has_expected_plane_sizes_and_frame_bits() {
        let frame = generate(37, COLOR);
        assert_eq!(frame.y.len(), (FRAME_WIDTH * FRAME_HEIGHT) as usize);
        assert_eq!(frame.u.len(), (CHROMA_WIDTH * CHROMA_HEIGHT) as usize);
        assert_eq!(frame.v.len(), (CHROMA_WIDTH * CHROMA_HEIGHT) as usize);
        let bits = frame_bits(37);
        for (bit, value) in bits.iter().enumerate() {
            let sample = frame.y[(16 * FRAME_WIDTH + bit as u32 * 32 + 16) as usize];
            assert_eq!(sample, if *value { 235 } else { 16 }, "bit {bit}");
        }
    }

    #[test]
    fn bars_convert_to_expected_limited_and_full_levels() {
        assert_eq!(rgb_to_yuv(BAR_COLORS[0], COLOR), (235, 128, 128));
        assert_eq!(rgb_to_yuv(BAR_COLORS[7], COLOR), (16, 128, 128));
        assert_eq!(rgb_to_yuv(BAR_COLORS[3], COLOR), (173, 42, 26));
        let full = YuvColor {
            matrix: YuvMatrix::Bt601,
            range: YuvRange::Full,
        };
        assert_eq!(rgb_to_yuv(BAR_COLORS[0], full), (255, 128, 128));
        assert_eq!(rgb_to_yuv(BAR_COLORS[7], full), (0, 128, 128));
    }

    #[test]
    fn timecode_renders_frame_and_wraps_at_total() {
        assert_eq!(format_timecode(0), "00:00.00 / 00:05.00  FRAME 000");
        assert_eq!(format_timecode(42), "00:00.70 / 00:05.00  FRAME 042");
        assert_eq!(format_timecode(300), "00:00.00 / 00:05.00  FRAME 000");
    }
}
