use brul_script::Error as ScriptError;
use brul_syntax::TypeName;

#[derive(Debug, thiserror::Error)]
pub enum ViewError {
    #[error(transparent)]
    Script(#[from] ScriptError),
    #[error(transparent)]
    Style(#[from] brul_gui::style::StyleError),
    #[error(transparent)]
    Edit(#[from] brul_gui::EditError),
    #[error("{} expects {}, got {}", .target, .expected, .found)]
    Expected {
        target: String,
        expected: &'static str,
        found: &'static str,
    },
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
    pub fn expected<E: TypeName + ?Sized>(
        target: impl Into<String>,
        expected: &E,
        found: &'static str,
    ) -> Self {
        Self::Expected {
            target: target.into(),
            expected: expected.type_name(),
            found,
        }
    }

    pub fn is_unknown_theme(&self) -> bool {
        matches!(
            self,
            Self::Style(brul_gui::style::StyleError::Snapshot(
                brul_syntax::style::SnapshotError::UnknownTheme(_)
            ))
        )
    }
}
