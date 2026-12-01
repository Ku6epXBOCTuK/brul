//! Window config data shared by codegen and runtime without `winit`/`wgpu` deps.

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowPosition {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Backend {
    #[default]
    Software,
    Gpu,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown backend: {0}")]
pub struct UnknownBackend(pub String);

impl FromStr for Backend {
    type Err = UnknownBackend;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "software" => Ok(Self::Software),
            "gpu" => Ok(Self::Gpu),
            other => Err(UnknownBackend(other.to_owned())),
        }
    }
}

impl fmt::Display for Backend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Software => f.write_str("software"),
            Self::Gpu => f.write_str("gpu"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowSettings {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub header_height: u32,
    pub frameless: bool,
    pub transparent: bool,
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
            transparent: true,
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
    fn backend_parses_from_its_name() {
        assert_eq!("software".parse(), Ok(Backend::Software));
        assert_eq!("gpu".parse(), Ok(Backend::Gpu));
        assert!("other".parse::<Backend>().is_err());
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
