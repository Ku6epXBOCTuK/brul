use brul::frame::{VideoFormat, YuvColor, YuvMatrix, YuvRange};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FallbackReason {
    NoCodec,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SourceMode {
    Decoder,
    Fallback(FallbackReason),
}

impl SourceMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Decoder => "DECODER: EXTERNAL YUV",
            Self::Fallback(FallbackReason::NoCodec) => "FALLBACK: NO CODEC",
        }
    }

    pub fn is_fallback(self) -> bool {
        matches!(self, Self::Fallback(_))
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Control {
    #[default]
    RunPause,
    Scrubber,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoScene {
    pub source: SourceMode,
    pub format: VideoFormat,
    pub color: YuvColor,
    pub running: bool,
    pub start_frame: u32,
    pub focus: Option<Control>,
}

impl Default for VideoScene {
    fn default() -> Self {
        Self {
            source: SourceMode::Decoder,
            format: VideoFormat::Nv12,
            color: YuvColor::BT709_LIMITED,
            running: true,
            start_frame: 0,
            focus: None,
        }
    }
}

pub fn format_from_code(code: u32) -> VideoFormat {
    match code {
        0 => VideoFormat::Nv12,
        _ => VideoFormat::I420,
    }
}

pub fn matrix_from_code(code: u32) -> YuvMatrix {
    match code {
        0 => YuvMatrix::Bt709,
        _ => YuvMatrix::Bt601,
    }
}

pub fn range_from_code(code: u32) -> YuvRange {
    match code {
        0 => YuvRange::Limited,
        _ => YuvRange::Full,
    }
}

pub fn focus_from_code(code: u32) -> Option<Control> {
    match code {
        1 => Some(Control::RunPause),
        2 => Some(Control::Scrubber),
        _ => None,
    }
}

impl VideoScene {
    pub fn format_code(&self) -> u32 {
        match self.format {
            VideoFormat::Nv12 => 0,
            VideoFormat::I420 => 1,
        }
    }

    pub fn matrix_code(&self) -> u32 {
        match self.color.matrix {
            YuvMatrix::Bt709 => 0,
            YuvMatrix::Bt601 => 1,
        }
    }

    pub fn range_code(&self) -> u32 {
        match self.color.range {
            YuvRange::Limited => 0,
            YuvRange::Full => 1,
        }
    }

    pub fn focus_code(&self) -> u32 {
        match self.focus {
            None => 0,
            Some(Control::RunPause) => 1,
            Some(Control::Scrubber) => 2,
        }
    }

    pub fn matrix_label(&self) -> &'static str {
        match self.color.matrix {
            YuvMatrix::Bt601 => "BT.601",
            YuvMatrix::Bt709 => "BT.709",
        }
    }

    pub fn range_label(&self) -> &'static str {
        match self.color.range {
            YuvRange::Limited => "LIMITED",
            YuvRange::Full => "FULL",
        }
    }

    pub fn format_label(&self) -> &'static str {
        match self.format {
            VideoFormat::Nv12 => "NV12",
            VideoFormat::I420 => "I420",
        }
    }

    pub fn format_line(&self) -> String {
        format!(
            "{}  640x360  {}  {}  -  shader YUV to RGB",
            self.format_label(),
            self.matrix_label(),
            self.range_label()
        )
    }
}
