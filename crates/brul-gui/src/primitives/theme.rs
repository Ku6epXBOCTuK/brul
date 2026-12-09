#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ThemeIndex(u8);

impl ThemeIndex {
    pub const fn new(index: u8) -> Self {
        Self(index)
    }

    pub const fn get(self) -> usize {
        self.0 as usize
    }
}

pub trait Theme: Copy + PartialEq + Into<ThemeIndex> + 'static {
    fn name(self) -> &'static str;
    fn parse(name: &str) -> Option<Self>;
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown theme '{name}'")]
pub struct UnknownTheme {
    name: String,
}

impl UnknownTheme {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}
