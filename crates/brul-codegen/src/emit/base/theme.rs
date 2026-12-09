use std::collections::HashMap;
use std::fmt::Write;

use brul_case::pascal;
use brul_syntax::ast::Position;
use brul_syntax::error::Error;
use brul_syntax::style::Stylesheet;

use crate::error_at;

pub(super) fn id(out: &mut String, stylesheet: &Stylesheet) -> Result<(), Error> {
    let mut variants = Vec::new();
    let mut seen: HashMap<String, &str> = HashMap::new();
    for theme in &stylesheet.themes {
        let name = pascal(&theme.name);
        if let Some(other) = seen.insert(name.clone(), &theme.name) {
            return Err(error_at(
                Position { line: 1, column: 1 },
                format!(
                    "themes '{other}' and '{}' share the variant ThemeId::{name}",
                    theme.name
                ),
            ));
        }
        variants.push((name, theme.name.as_str()));
    }
    let mut declarations = String::new();
    let mut list = String::new();
    let mut names = String::new();
    let mut indices = String::new();
    for (index, (name, theme)) in variants.iter().enumerate() {
        let _ = writeln!(declarations, "    {name},");
        let _ = writeln!(list, "        ThemeId::{name},");
        let _ = writeln!(names, "            Self::{name} => {theme:?},");
        let _ = writeln!(indices, "            Self::{name} => {index},");
    }
    let name_arms = if variants.is_empty() {
        "        match self {}\n".to_owned()
    } else {
        format!("        match self {{\n{names}        }}\n")
    };
    let index_arms = if variants.is_empty() {
        "        match self {}\n".to_owned()
    } else {
        format!("        match self {{\n{indices}        }}\n")
    };
    let repr = if variants.is_empty() {
        ""
    } else {
        "#[repr(u8)]\n"
    };
    let _ = write!(
        out,
        "#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
{repr}pub enum ThemeId {{
{declarations}}}

impl ThemeId {{
    pub const ALL: &'static [ThemeId] = &[
{list}    ];

    pub const fn index(self) -> usize {{
{index_arms}    }}
}}

impl From<ThemeId> for brul::gui::ThemeIndex {{
    fn from(theme: ThemeId) -> Self {{
        Self::new(theme.index() as u8)
    }}
}}

impl brul::Theme for ThemeId {{
    fn name(self) -> &'static str {{
{name_arms}    }}

    fn parse(name: &str) -> Option<Self> {{
        Self::ALL
            .iter()
            .copied()
            .find(|theme| brul::Theme::name(*theme) == name)
    }}
}}

impl std::str::FromStr for ThemeId {{
    type Err = brul::UnknownTheme;

    fn from_str(name: &str) -> Result<Self, Self::Err> {{
        <Self as brul::Theme>::parse(name).ok_or_else(|| brul::UnknownTheme::new(name))
    }}
}}
"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use brul_case::pascal;

    #[test]
    fn a_theme_name_becomes_a_variant() {
        assert_eq!(pascal("dark"), "Dark");
        assert_eq!(pascal("high-contrast"), "HighContrast");
    }
}
