//! Window config data shared by codegen and runtime without `winit`/`wgpu` deps.

use std::sync::Arc;

use brul_style::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowPosition {
    pub x: f64,
    pub y: f64,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    PartialEq,
    strum::EnumString,
    strum::Display,
    strum::IntoStaticStr,
)]
#[strum(
    serialize_all = "lowercase",
    parse_err_ty = UnknownBackend,
    parse_err_fn = unknown_backend
)]
pub enum Backend {
    #[default]
    Software,
    Gpu,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown backend: {0}")]
pub struct UnknownBackend(pub String);

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("shader effects require the gpu backend")]
pub struct GpuRequired;

fn unknown_backend(value: &str) -> UnknownBackend {
    UnknownBackend(value.to_owned())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Background(Color);

impl Background {
    pub const TRANSPARENT: Self = Self(Color::TRANSPARENT);
    pub const DEFAULT_OPAQUE: Self = Self(Color {
        r: 20,
        g: 23,
        b: 28,
        a: 255,
    });

    pub const fn solid(color: Color) -> Self {
        Self(color)
    }

    pub const fn color(self) -> Color {
        self.0
    }

    pub const fn is_transparent(self) -> bool {
        self.0.a == 0
    }
}

impl Default for Background {
    fn default() -> Self {
        Self::TRANSPARENT
    }
}

impl From<Color> for Background {
    fn from(color: Color) -> Self {
        Self(color)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowSettings {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub header_height: u32,
    pub frameless: bool,
    pub background: Background,
    pub visible: bool,
    pub centered: bool,
    pub position: Option<WindowPosition>,
    pub scroll: bool,
    pub icon: Option<Arc<[u8]>>,
    pub backend: Backend,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            title: String::from("BRUL"),
            width: 960,
            height: 640,
            header_height: 48,
            frameless: true,
            background: Background::TRANSPARENT,
            visible: true,
            centered: false,
            position: None,
            scroll: true,
            icon: None,
            backend: Backend::Software,
        }
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum WindowConfigError {
    #[error("window size must be greater than zero")]
    EmptySize,
    #[error("header is taller than the window")]
    HeaderTooTall,
    #[error("window position must be finite")]
    InvalidPosition,
}

impl WindowSettings {
    pub fn validate(&self) -> Result<(), WindowConfigError> {
        if self.width == 0 || self.height == 0 {
            return Err(WindowConfigError::EmptySize);
        }
        if self.header_height > self.height {
            return Err(WindowConfigError::HeaderTooTall);
        }
        if self
            .position
            .is_some_and(|position| !position.x.is_finite() || !position.y.is_finite())
        {
            return Err(WindowConfigError::InvalidPosition);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_are_valid() {
        assert!(WindowSettings::default().validate().is_ok());
    }

    #[test]
    fn transparency_comes_from_the_background_alpha() {
        assert!(Background::TRANSPARENT.is_transparent());
        assert!(!Background::DEFAULT_OPAQUE.is_transparent());
        assert_eq!(
            Background::DEFAULT_OPAQUE.color(),
            Color::rgba(20, 23, 28, 255)
        );
    }

    #[test]
    fn backend_parses_from_its_name() {
        assert_eq!("software".parse(), Ok(Backend::Software));
        assert_eq!("gpu".parse(), Ok(Backend::Gpu));
        assert!("other".parse::<Backend>().is_err());
        assert_eq!(Backend::Software.to_string(), "software");
        assert_eq!(Backend::Gpu.to_string(), "gpu");
    }

    #[test]
    fn invalid_settings_name_the_failing_rule() {
        let settings = WindowSettings {
            width: 0,
            ..WindowSettings::default()
        };
        assert_eq!(settings.validate(), Err(WindowConfigError::EmptySize));

        let settings = WindowSettings {
            height: 40,
            header_height: 41,
            ..WindowSettings::default()
        };
        assert_eq!(settings.validate(), Err(WindowConfigError::HeaderTooTall));

        let settings = WindowSettings {
            position: Some(WindowPosition {
                x: f64::INFINITY,
                y: 0.0,
            }),
            ..WindowSettings::default()
        };
        assert_eq!(settings.validate(), Err(WindowConfigError::InvalidPosition));
    }
}
