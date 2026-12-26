use brul::{Component, CoreError};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Control {
    Increment,
    OpenResult,
    Back,
    Reset,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum State {
    Home { count: u32 },
    Result { count: u32 },
}

impl Default for State {
    fn default() -> Self {
        Self::Home { count: 0 }
    }
}

impl State {
    pub fn from_component(component: &mut Component) -> Result<Self, CoreError> {
        let screen = component.slot::<String>("screen", "home".to_owned())?.get();
        let count = component.slot::<u32>("count", 0)?.get();
        Ok(match screen.as_str() {
            "result" => Self::Result { count },
            _ => Self::Home { count },
        })
    }

    pub fn store(&self, component: &mut Component) -> Result<(), CoreError> {
        component
            .slot::<String>("screen", "home".to_owned())?
            .set(self.screen().to_owned());
        component.slot::<u32>("count", 0)?.set(self.counter());
        Ok(())
    }

    pub fn activate(&mut self, control: Control) {
        match (*self, control) {
            (Self::Home { count }, Control::Increment) => {
                *self = Self::Home { count: count + 1 };
            }
            (Self::Home { count }, Control::OpenResult) => {
                *self = Self::Result { count };
            }
            (Self::Result { count }, Control::Back) => {
                *self = Self::Home { count };
            }
            (Self::Result { .. }, Control::Reset) => {
                *self = Self::default();
            }
            (state, control) => unreachable!("invalid activation {control:?} for {state:?}"),
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::Home { .. } => "MINIMAL PROBE",
            Self::Result { .. } => "RESULT",
        }
    }

    pub fn counter(&self) -> u32 {
        match self {
            Self::Home { count } | Self::Result { count } => *count,
        }
    }

    fn screen(&self) -> &'static str {
        match self {
            Self::Home { .. } => "home",
            Self::Result { .. } => "result",
        }
    }
}
