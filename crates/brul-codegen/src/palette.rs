use brul_syntax::ast::Position;
use brul_syntax::error::Error;
use brul_syntax::style::{self, Theme};
use brul_syntax::uses::{self, ServiceKind};

use crate::error_at;

pub const PATH: &str = "palette";

const SOURCE: &str = include_str!("../../../palettes/palette.brul");

pub(crate) fn themes() -> Vec<Theme> {
    resolve(&[uses::Service {
        kind: ServiceKind::Palette,
        path: PATH.to_owned(),
    }])
    .expect("the shared palette must parse")
}

pub fn resolve(services: &[uses::Service]) -> Result<Vec<Theme>, Error> {
    let mut themes = None;
    for service in services {
        let ServiceKind::Palette = service.kind;
        if service.path != PATH {
            return Err(error_at(
                Position { line: 1, column: 1 },
                format!("unknown palette '{}': available: {PATH}", service.path),
            ));
        }
        if themes.is_some() {
            return Err(error_at(
                Position { line: 1, column: 1 },
                "palette service is defined twice",
            ));
        }
        themes = Some(
            style::parse_file(SOURCE)
                .map_err(|error| error.named("palette.brul".to_owned()))?
                .themes,
        );
    }
    Ok(themes.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::{PATH, resolve};
    use brul_syntax::uses::{Service, ServiceKind};

    fn palette() -> Service {
        Service {
            kind: ServiceKind::Palette,
            path: PATH.to_owned(),
        }
    }

    #[test]
    fn palette_service_loads_the_declared_themes() {
        let themes = resolve(&[palette()]).unwrap();
        assert_eq!(
            themes
                .iter()
                .map(|theme| theme.name.as_str())
                .collect::<Vec<_>>(),
            ["dark", "light"]
        );
        assert_eq!(themes[0].properties.len(), 8);
        assert_eq!(themes[1].properties.len(), 8);
    }

    #[test]
    fn root_style_takes_themes_from_the_service() {
        let source = crate::parse_source(
            r#"<use>use @palette from "palette";</use>
<markup>window Demo (title: "demo") { }</markup>"#,
        )
        .unwrap();
        assert_eq!(source.stylesheet.themes, resolve(&[palette()]).unwrap());
    }

    #[test]
    fn a_root_with_the_palette_service_accepts_theme_refs() {
        let source = crate::parse_source(
            r#"<use>use @palette from "palette";</use>
<markup>window Demo (title: "demo") { }</markup>
<style>.a { color: theme.accent; }</style>"#,
        )
        .expect("root with the palette service");
        assert_eq!(source.stylesheet.themes.len(), 2);
    }

    #[test]
    fn a_component_accepts_theme_refs_without_a_local_source() {
        crate::parse_source(
            r#"<markup>component Button { }</markup>
<style>.button { color: theme.accent; }</style>"#,
        )
        .expect("component entry");
    }

    #[test]
    fn a_root_with_a_palette_service_cannot_declare_a_theme() {
        let Err(error) = crate::parse_source(
            r#"<use>use @palette from "palette";</use>
<markup>window Demo (title: "demo") { }</markup>
<style>theme dark { accent: #ffffff; }</style>"#,
        ) else {
            panic!("expected a theme error");
        };
        assert_eq!(
            error.message(),
            "a root with a palette service cannot declare themes"
        );
    }

    #[test]
    fn unknown_palette_names_the_available_source() {
        let mut service = palette();
        service.path = "other".to_owned();
        let error = resolve(&[service]).unwrap_err();
        assert_eq!(
            error.message(),
            "unknown palette 'other': available: palette"
        );
    }
}
