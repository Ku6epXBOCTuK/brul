use crate::CoreError;

#[derive(Debug, thiserror::Error)]
pub enum ViewError {
    #[error(transparent)]
    Core(#[from] CoreError),
    #[error(transparent)]
    Style(#[from] brul_gui::style::StyleError),
    #[error(transparent)]
    Edit(#[from] brul_gui::EditError),
    #[error("cannot decode video source: {0}")]
    DecodeIo(#[from] std::io::Error),
    #[error("cannot decode video frame: {0}")]
    DecodeImage(String),
    #[error("video source has no frames")]
    DecodeEmpty,
    #[error("texture: {0}")]
    Texture(#[from] brul_gui::TextureError),
    #[error("unknown {target}: {value}")]
    UnknownValue { target: &'static str, value: String },
}

impl ViewError {
    pub fn is_unknown_theme(&self) -> bool {
        matches!(
            self,
            Self::Style(brul_gui::style::StyleError::Snapshot(
                brul_syntax::style::SnapshotError::UnknownTheme(_)
            ))
        )
    }
}
