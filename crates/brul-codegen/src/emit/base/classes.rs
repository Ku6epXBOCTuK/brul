use std::collections::HashMap;

use brul_syntax::ast::Position;
use brul_syntax::style::Stylesheet;

use crate::emit::class;
use crate::error_at;

use super::Out;

#[derive(Default)]
pub(super) struct ClassNames {
    names: Vec<String>,
    indices: HashMap<String, usize>,
}

pub(super) fn index(names: &mut ClassNames, name: &str) -> usize {
    if let Some(&index) = names.indices.get(name) {
        return index;
    }
    let index = names.names.len();
    names.names.push(name.to_owned());
    names.indices.insert(name.to_owned(), index);
    index
}

pub(super) fn statics(
    out: &mut Out<'_>,
    prefix: &str,
    stylesheet: &Stylesheet,
    names: &ClassNames,
) -> Result<(), brul_syntax::error::Error> {
    let themes = themes(stylesheet);
    let count = names.names.len();
    let table = constant(prefix);
    out.end();
    out.line(format_args!("#[allow(dead_code)]"));
    out.line(format_args!(
        "static {table}: std::sync::LazyLock<[brul::gui::Class; {}]> = std::sync::LazyLock::new(|| [",
        themes.len() * count
    ));
    out.indented(|out| -> Result<(), brul_syntax::error::Error> {
        for theme in &themes {
            for name in &names.names {
                let class = brul_gui::style::class(stylesheet, name, *theme).map_err(|error| {
                    error_at(
                        Position { line: 1, column: 1 },
                        format!("class '{name}': {error}"),
                    )
                })?;
                class::literal(out, &class);
                out.push(format_args!(","));
                out.end();
            }
        }
        Ok(())
    })?;
    out.line(format_args!("]);"));
    out.end();
    out.line(format_args!("#[allow(dead_code)]"));
    out.line(format_args!(
        "fn {prefix}classes() -> &'static [brul::gui::Class] {{ &*{table} }}"
    ));
    out.line(format_args!("#[allow(dead_code)]"));
    out.line(format_args!(
        "fn {prefix}class_count() -> usize {{ {count} }}"
    ));
    out.line(format_args!("#[allow(dead_code)]"));
    out.line(format_args!(
        "fn {prefix}theme_count() -> usize {{ {} }}",
        themes.len()
    ));
    out.line(format_args!("#[allow(dead_code)]"));
    out.line(format_args!(
        "fn {prefix}has_theme(theme: brul::gui::ThemeIndex) -> bool {{ theme.get() < {} }}",
        themes.len()
    ));
    out.end();
    out.line(format_args!("#[allow(dead_code)]"));
    out.line(format_args!(
        "fn {prefix}theme_name(theme: brul::gui::ThemeIndex) -> Option<&'static str> {{"
    ));
    out.indented(|out| {
        out.line(format_args!("match theme.get() {{"));
        out.indented(|out| {
            for (index, theme) in themes.iter().enumerate() {
                match theme {
                    Some(name) => out.line(format_args!("{index} => Some({name:?}),")),
                    None => out.line(format_args!("{index} => None,")),
                }
            }
            out.line(format_args!("_ => None,"));
        });
        out.line(format_args!("}}"));
    });
    out.line(format_args!("}}"));
    out.end();
    out.line(format_args!("#[allow(dead_code)]"));
    out.line(format_args!("fn {prefix}resolve_class(theme: brul::gui::ThemeIndex, name: &str) -> Option<brul::gui::Class> {{"));
    out.indented(|out| {
        out.line(format_args!(
            "brul::gui::style::class({prefix}styles(), name, {prefix}theme_name(theme)).ok()"
        ));
    });
    out.line(format_args!("}}"));
    out.end();
    out.line(format_args!("#[allow(dead_code)]"));
    out.line(format_args!(
        "fn {prefix}register_classes(tree: &mut brul::gui::WidgetTree) {{"
    ));
    out.indented(|out| {
        out.line(format_args!("tree.set_theme_check({prefix}has_theme);"));
    });
    out.line(format_args!("}}"));
    Ok(())
}

fn themes(stylesheet: &Stylesheet) -> Vec<Option<&str>> {
    let mut themes: Vec<Option<&str>> = stylesheet
        .themes
        .iter()
        .map(|theme| Some(theme.name.as_str()))
        .collect();
    if themes.is_empty() {
        themes.push(None);
    }
    themes
}

fn constant(prefix: &str) -> String {
    format!("{}CLASSES", prefix.to_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_index_reuses_an_existing_entry() {
        let mut names = ClassNames::default();
        assert_eq!(index(&mut names, "first"), 0);
        assert_eq!(index(&mut names, "second"), 1);
        assert_eq!(index(&mut names, "first"), 0);
        assert_eq!(names.names, ["first", "second"]);
    }
}
