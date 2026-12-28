use brul_frame::{PixelFilter, VideoFormat, VideoParams};
use bytemuck::{Pod, Zeroable};

pub const VIDEO_SHADER: &str = include_str!("video.wgsl");

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum VideoPipelineKind {
    I420Linear,
    I420Nearest,
    Nv12Linear,
    Nv12Nearest,
}

impl VideoPipelineKind {
    pub fn new(format: VideoFormat, filter: PixelFilter) -> Self {
        match (format, filter) {
            (VideoFormat::I420, PixelFilter::Linear) => Self::I420Linear,
            (VideoFormat::I420, PixelFilter::Nearest) => Self::I420Nearest,
            (VideoFormat::Nv12, PixelFilter::Linear) => Self::Nv12Linear,
            (VideoFormat::Nv12, PixelFilter::Nearest) => Self::Nv12Nearest,
        }
    }

    pub fn entry_point(self) -> &'static str {
        match self {
            Self::I420Linear => "fs_video_i420_linear",
            Self::I420Nearest => "fs_video_i420_nearest",
            Self::Nv12Linear => "fs_video_nv12_linear",
            Self::Nv12Nearest => "fs_video_nv12_nearest",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct VideoParamsUniform {
    pub row_r: [f32; 4],
    pub row_g: [f32; 4],
    pub row_b: [f32; 4],
}

impl From<VideoParams> for VideoParamsUniform {
    fn from(params: VideoParams) -> Self {
        Self {
            row_r: params.row_r,
            row_g: params.row_g,
            row_b: params.row_b,
        }
    }
}
