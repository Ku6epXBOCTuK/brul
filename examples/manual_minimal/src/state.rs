use brul::{Component, Error, Value};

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
    pub fn from_component(component: &Component) -> Result<Self, Error> {
        let screen = component.read("screen")?;
        let count = match component.read("count")? {
            Value::Number(number) => number as u32,
            _ => 0,
        };
        Ok(match screen.as_text() {
            Some("result") => Self::Result { count },
            _ => Self::Home { count },
        })
    }

    pub fn store(&self, component: &mut Component) -> Result<(), Error> {
        component.assign("screen", Value::from(self.screen()))?;
        component.assign("count", Value::from(f64::from(self.counter())))?;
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
