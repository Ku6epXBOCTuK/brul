mod capture;
mod device;
mod effects;
mod frame;
mod textures;

use std::collections::{HashMap, HashSet};

use brul_gui::{Color, WidgetId};

#[cfg(debug_assertions)]
use crate::capture::PixelFormat;
use crate::gpu_frame::FrameCache;

use effects::{EffectPipeline, EffectUploadCache};
use textures::Textures;

pub(crate) struct GpuDevice {
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) instance: wgpu::Instance,
}

pub(crate) enum Target {
    Surface(wgpu::Surface<'static>),
    Offscreen(wgpu::Texture),
}

pub(crate) struct Gpu {
    background: Color,
    pub(crate) target: Target,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    _instance: wgpu::Instance,
    pub(crate) config: wgpu::SurfaceConfiguration,
    shape_layout: wgpu::BindGroupLayout,
    shape_bind_group: Option<wgpu::BindGroup>,
    shape_pipeline: wgpu::RenderPipeline,
    viewport_buffer: wgpu::Buffer,
    viewport: [u8; 8],
    instance_buffer: wgpu::Buffer,
    instance_capacity: usize,
    clip_buffer: wgpu::Buffer,
    clip_capacity: usize,
    shape_index_buffer: wgpu::Buffer,
    shape_index_capacity: usize,
    quad_pipeline: wgpu::RenderPipeline,
    quad_buffer: wgpu::Buffer,
    quad_capacity: usize,
    quad_index_buffer: wgpu::Buffer,
    quad_index_capacity: usize,
    textures: Textures,
    frame: FrameCache,
    effects_enabled: bool,
    effect_pipelines: HashMap<&'static str, EffectPipeline>,
    effect_layout: wgpu::BindGroupLayout,
    effect_empty_layout: wgpu::BindGroupLayout,
    effect_empty_group: wgpu::BindGroup,
    effect_sampler: wgpu::Sampler,
    effect_uniform_buffer: wgpu::Buffer,
    effect_uploads: EffectUploadCache,
    effect_nodes: HashSet<WidgetId>,
    effect_instances: Vec<brul_gpu::effect::EffectInstance>,
    effect_ranges: Vec<effects::EffectRange>,
    effect_buffer: wgpu::Buffer,
    effect_capacity: usize,
    effect_backdrop: wgpu::Texture,
    effect_backdrop_view: wgpu::TextureView,
    effect_history: [wgpu::Texture; 2],
    effect_history_views: [wgpu::TextureView; 2],
    effect_history_write: usize,
    #[cfg(debug_assertions)]
    capture_format: PixelFormat,
    #[cfg(debug_assertions)]
    capture_premultiplied: bool,
    capture: bool,
    captured: Option<Vec<u8>>,
    scratch: frame::FrameScratch,
}
